//! The design as it was when the question was asked. It stays the same while the agent works on its answer, whatever the
//! user does in the meantime.

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use ecad_actions::{BoardFile, Draft, Layered, Start, loads::loads_of};
use ecad_connect::Connectivity;
use ecad_edit::schematic::Change;
use ecad_model::{Board, NetId, Point, Schematic, to_mm};
use ecad_needs::Rail;
use ecad_nets::Nets;
use ecad_parts::Libraries;
use ecad_render::Scene;
use ecad_sim::Setup;

use crate::{
    assistant::documents::Documents,
    background::on_few_cores,
    checks::{Before, Findings, Found, Set, State, is_same_layout},
    design::{
        Design,
        connections::Connections,
        facts::Facts,
        join::{joined, with_nets},
    },
    drawings::{film::Snapshot, net_colours::of_sheets},
    editing::relayer::under_new_names,
    proposals::{self, Count},
    workspace::Workspace,
};

pub(crate) struct Known {
    pub(super) design: Arc<Design>,
    /// The design as the user has it, when `design` is a draft.
    pub(in crate::assistant) asked: Arc<Design>,
    pub(super) rails: Vec<Rail>,
    /// What the user has set up for simulating.
    pub(super) setup: Setup,
    /// What the board may reach, in °C.
    pub(super) limit: f64,
    pub(super) connections: Option<Arc<Connections>>,
    /// What the tables of errors show, where that is about the design as it is.
    shown: [Option<(Arc<Findings>, Vec<String>)>; 2],
    /// Running the checks where it isn't, and what that found.
    before: Before,
    found: OnceLock<Option<Found>>,
    /// The parts there are to build with.
    pub(in crate::assistant) libraries: Arc<Libraries>,
    /// Where KiCad has its own.
    pub(in crate::assistant) kicad: PathBuf,
    /// The datasheets.
    pub(in crate::assistant) documents: Arc<Documents>,
    /// The user doesn't want the answer any more.
    pub(super) stop: Arc<AtomicBool>,
    /// Every net by its short name and its whole one.
    net_names: HashSet<String>,
}

impl Workspace {
    /// What the tools read from now on.
    pub(crate) fn known(&self) -> Known {
        let shown = Set::ALL.map(|set| {
            let checking = self.checks.of(set);
            let is_known = matches!(checking.state, State::Done) && !self.is_out_of_date(set);
            let findings = checking.findings.clone().filter(|_| is_known)?;
            let missed = self.not_checked(set).into_iter().map(str::to_owned).collect();
            Some((findings, missed))
        });
        Known {
            design: self.design.clone(),
            asked: self.design.clone(),
            rails: self.simulation.rails.clone(),
            setup: self.simulation.completed(&self.design),
            limit: self.simulation.board_limit(),
            connections: self.connections.clone(),
            shown,
            before: self.before(),
            found: OnceLock::new(),
            libraries: Arc::new(self.libraries()),
            kicad: self.parts.places.folders.shared.clone(),
            documents: self.assistant.documents.clone(),
            stop: Arc::default(),
            net_names: net_names(&self.design),
        }
    }
}

/// Nothing but what goes for the nets of a board.
fn bare(board: &Board) -> Board {
    Board {
        net_settings: board.net_settings.clone(),
        ..Board::default()
    }
}

/// The setup with the loads of a draft, and the names that layers have in it.
fn setup_of(setup: &Setup, layered: Option<&Layered>, board: &Board) -> Setup {
    let mut setup = setup.clone();
    if let Some(layered) = layered {
        let now = (setup.copper.thickness_um, setup.necks);
        (setup.copper.thickness_um, setup.necks) = under_new_names(&now, &layered.names);
    }
    setup.set_loads(loads_of(board));
    setup.forget_bases();
    setup
}

fn net_names(design: &Design) -> HashSet<String> {
    let whole = |net: &NetId| design.board.nets[net.0 as usize].name.to_string();
    let nets = design.facts.net_list.iter();
    nets.flat_map(|net| [design.net_name(*net), whole(net)]).collect()
}

impl Known {
    /// A place on the board, from the corner of the page as in all that the tools take. The window may measure from
    /// elsewhere, which the assistant is told with each question.
    pub(super) fn at(&self, place: Point) -> String {
        format!("x {:.2}, y {:.2} mm", to_mm(place.x), to_mm(place.y))
    }

    /// Whether an answer means a part, a pin or a net by this. A net has to be marked as a name, as many are called what
    /// other things are, but for those that begin as only a supply does.
    pub(crate) fn is_name(&self, name: &str, is_marked: bool) -> bool {
        if (is_marked || name.starts_with('+')) && self.net_names.contains(name) {
            return true;
        }
        let (parts, board) = (&self.design.facts.part_of, &self.design.board);
        let has_pin = |(part, pin): (&str, &str)| {
            let part = parts.get(part).and_then(|part| board.footprints.get(*part));
            part.is_some_and(|part| part.pads.iter().any(|pad| *pad.number == *pin))
        };
        parts.contains_key(name) || name.rsplit_once('.').is_some_and(has_pin)
    }

    /// What one set of checks finds, and what it couldn't check. Running it can take many seconds.
    pub(super) fn checked(&self, set: Set) -> Result<(&Findings, &[String]), String> {
        if let Some((findings, missed)) = &self.shown[set as usize] {
            return Ok((findings, missed));
        }
        let found = self.found.get_or_init(|| on_few_cores(|| self.before.run()));
        let found = found.as_ref().ok_or("The checks were stopped.")?;
        match found.of(set) {
            None => Err(format!("There is no {} to check.", set.subject())),
            Some(Err(why)) => Err(format!("Couldn't check the {}. {why}", set.subject())),
            Some(Ok((findings, missed))) => Ok((findings, missed)),
        }
    }

    /// What a draft of this design begins from. An error says why its rules can't be read.
    pub(super) fn start(&self) -> Result<Start, String> {
        let design = &self.design;
        Ok(Start {
            board: match (design.has_board, design.begun()) {
                (true, _) => design.board.clone(),
                (false, Some(begun)) => begun.board,
                // The parts on it are only made up from the schematic.
                (false, None) => bare(&design.board),
            },
            schematic: Schematic::clone(&design.schematic),
            settings: design.demands.board.clone()?,
            libraries: self.libraries.clone(),
            file: design.file.as_ref().map(|file| BoardFile {
                path: file.path.clone(),
                loaded: file.loaded().clone(),
            }),
        })
    }

    /// Whether a draft was made from this very design.
    pub(super) fn is_start_of(&self, draft: &Draft) -> bool {
        let (from, design) = (draft.from(), &self.design);
        let is_same_board = !design.has_board || is_same_layout(&from.board, &design.board);
        is_same_board && Change::between(&from.schematic, &design.schematic).is_empty()
    }

    pub(in crate::assistant) fn design(&self) -> &Design {
        &self.design
    }

    /// The same for another question.
    pub(in crate::assistant) fn again(&self) -> Self {
        Self {
            design: self.design.clone(),
            asked: self.asked.clone(),
            rails: self.rails.clone(),
            setup: self.setup.clone(),
            limit: self.limit,
            connections: self.connections.clone(),
            shown: self.shown.clone(),
            before: self.before.of_design(self.design.clone()),
            found: OnceLock::new(),
            libraries: self.libraries.clone(),
            kicad: self.kicad.clone(),
            documents: self.documents.clone(),
            stop: Arc::default(),
            net_names: self.net_names.clone(),
        }
    }

    /// The same design as a draft has it, of which nothing is known yet.
    pub(super) fn with_draft(&self, draft: &Draft) -> Self {
        let layered = draft.layered();
        let mut design = match layered {
            Some(layered) => self.design.with_layered(layered),
            None => Design::clone(&self.design),
        };
        // Its layers alone make a board of an empty file.
        design.has_board |= draft.board().is_drawn() || layered.is_some();
        if design.has_board {
            design.board = draft.board().clone();
        } else {
            design.board.net_settings = draft.board().net_settings.clone();
            design.board.settle_classes();
        }
        if let Some(colours) = &mut design.sheet_style.net_colours {
            *colours = of_sheets(&design.board.net_settings);
        }
        if draft.is_on_sheets() {
            design.schematic = Arc::new(draft.schematic().clone());
            design.nets = Arc::new(Nets::build(&design.schematic));
            design.board = match design.has_board {
                true => with_nets(design.board, &design.schematic, &design.nets),
                false => joined(bare(&design.board), &design.schematic, &design.nets),
            };
        }
        design.use_made(draft.made().clone());
        design.facts = Arc::new(Facts::new(&design.board, &design.schematic, &design.nets));
        if layered.is_some() {
            // The user is shown this board as it is. Any other goes on from the drawing there is.
            design.scene = Arc::new(Scene::build(&design.fitted(&design.board)));
        }
        let design = Arc::new(design);
        let connections = Connections::new(Connectivity::new(&design.board), &design.board);
        Self {
            rails: self.rails.clone(),
            setup: setup_of(&self.setup, layered.map(|layered| &**layered), &design.board),
            limit: self.limit,
            connections: Some(Arc::new(connections)),
            shown: [
                None,
                self.shown[Set::Schematic as usize]
                    .clone()
                    .filter(|_| !draft.is_on_sheets()),
            ],
            before: self.before.of_design(design.clone()),
            found: OnceLock::new(),
            asked: self.asked.clone(),
            libraries: draft.libraries().clone(),
            kicad: self.kicad.clone(),
            documents: self.documents.clone(),
            stop: self.stop.clone(),
            net_names: net_names(&design),
            design,
        }
    }

    /// The design with what is still to route, to be watched.
    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot {
            design: self.design.clone(),
            connections: self.connections.clone(),
        }
    }

    /// The design and what is known of its checks, for the user to compare with another.
    pub(in crate::assistant) fn state(&self) -> proposals::State {
        let count = |set: Set| {
            let ran = || self.found.get()?.as_ref()?.of(set)?.as_ref().ok();
            let shown = self.shown[set as usize].as_ref();
            let shown = shown.map(|(found, missed)| (&**found, missed));
            let found = shown.or_else(|| ran().map(|(found, missed)| (found, missed)));
            found.map(|(found, missed)| Count::new(found, missed))
        };
        proposals::State {
            checks: self.before.afresh(),
            found: Set::ALL.map(count),
            setup: self.setup.clone(),
        }
    }

    /// What is known already of a set, without running it.
    pub(super) fn already_checked(&self, set: Set) -> Option<&Findings> {
        self.shown[set as usize].as_ref().map(|(findings, _)| &**findings)
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Ends whatever is being worked out for an answer nobody waits for any more.
    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.before.progress.stop();
    }
}
