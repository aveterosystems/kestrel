//! The design as it was when the question was asked. It stays the same while the agent works on its answer, whatever the
//! user does in the meantime.

use std::{
    collections::HashSet,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use ecad_connect::Connectivity;
use ecad_model::{Board, NetId};
use ecad_needs::Rail;
use ecad_sim::Setup;

use crate::{
    background::on_few_cores,
    checks::{Before, Findings, Found, Set, State},
    design::{Design, connections::Connections, facts::Facts},
    proposals::{self, Count},
    workspace::Workspace,
};

pub(crate) struct Known {
    pub(super) design: Arc<Design>,
    pub(super) rails: Vec<Rail>,
    /// What the user has set up for simulating.
    pub(super) setup: Setup,
    pub(super) connections: Option<Arc<Connections>>,
    /// What the tables of errors show, where that is about the design as it is.
    shown: [Option<(Arc<Findings>, Vec<String>)>; 2],
    /// Running the checks where it isn't, and what that found.
    before: Before,
    found: OnceLock<Option<Found>>,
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
            rails: self.simulation.rails.clone(),
            setup: self.simulation.completed(&self.design),
            connections: self.connections.clone(),
            shown,
            before: self.before(),
            found: OnceLock::new(),
            stop: Arc::default(),
            net_names: net_names(&self.design),
        }
    }
}

fn net_names(design: &Design) -> HashSet<String> {
    let whole = |net: &NetId| design.board.nets[net.0 as usize].name.to_string();
    let nets = design.facts.net_list.iter();
    nets.flat_map(|net| [design.net_name(*net), whole(net)]).collect()
}

impl Known {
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

    /// The same design with another board, of which nothing is known yet.
    pub(super) fn with_board(&self, board: Board) -> Self {
        let mut design = Design::clone(&self.design);
        design.facts = Arc::new(Facts::new(&board, &design.schematic, &design.nets));
        design.board = board;
        let design = Arc::new(design);
        let connections = Connections::new(Connectivity::new(&design.board), &design.board);
        Self {
            rails: self.rails.clone(),
            setup: self.setup.clone(),
            connections: Some(Arc::new(connections)),
            shown: [None, self.shown[Set::Schematic as usize].clone()],
            before: self.before.of_design(design.clone()),
            found: OnceLock::new(),
            stop: self.stop.clone(),
            net_names: self.net_names.clone(),
            design,
        }
    }

    /// The board and what is known of its checks, for the user to compare with another.
    pub(super) fn state(&self) -> proposals::State {
        let ran = || self.found.get()?.as_ref()?.of(Set::Board)?.as_ref().ok();
        let shown = self.shown[Set::Board as usize]
            .as_ref()
            .map(|(found, missed)| (&**found, missed));
        let found = shown.or_else(|| ran().map(|(found, missed)| (found, missed)));
        proposals::State {
            checks: self.before.afresh(),
            found: found.map(|(found, missed)| Count::new(found, missed)),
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
