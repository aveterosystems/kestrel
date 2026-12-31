//! What came of laying a board out: what a designer who has to sign it looks at first.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;

use ecad_actions::Size;
use ecad_model::{Board, NetId, Nm, StackKind, StackLayer, TrackShape, mm, to_mm};
use ecad_sim::{Aim, Control, Solver, Study};

use super::{Arm, Bench, is_ground};
use crate::kicad_trial::faults;

/// Kinds of fault that have nothing to do with copper, or that are no more than a hint.
const NOT_COPPER: [&str; 10] = [
    "lib_footprint",
    "silk",
    "courtyard",
    "text_",
    "nonmirrored",
    "missing_courtyard",
    "footprint",
    "solder_mask_bridge",
    "via_dangling",
    "track_dangling",
];

pub struct Figures {
    name: String,
    arm: Arm,
    /// How many connections are open.
    open: usize,
    faults: BTreeMap<String, usize>,
    /// The most volts that a load loses on its way, as a share of its supply and in millivolts.
    lost: Option<(f64, f64)>,
    /// Watts lost in copper.
    watts: Option<f64>,
    length: f64,
    /// Vias of nets that aren't ground, and of those that nothing in the loads feeds.
    vias: (usize, usize),
    /// Corners of a right angle or sharper.
    sharp: usize,
    seconds: f64,
}

impl Figures {
    pub const HEAD: &str = "board\tsupplies\topen\terrors\tworst load\twatts\tmm\tvias\tsignal vias\tsharp\ts\tkinds";

    pub fn of(bench: &Bench, name: &str, arm: Arm, board: &Board, seconds: f64) -> Self {
        let file = bench.trial.save(board, &format!("{name}-{arm:?}"));
        if let Some(out) = std::env::var_os("SUPPLIES_OUT") {
            std::fs::create_dir_all(&out).unwrap();
            for kind in ["kicad_pcb", "kicad_pro"] {
                let from = file.with_extension(kind);
                std::fs::copy(&from, std::path::Path::new(&out).join(from.file_name().unwrap())).unwrap();
            }
        }
        let mut faults = faults(&file);
        faults.retain(|kind, _| !NOT_COPPER.iter().any(|other| kind.starts_with(other)));
        let (lost, watts) = power(bench, board).unzip();
        let size = Size::of(board);
        let supplies: Vec<&str> = bench.setup.sources.iter().map(|source| &*source.from.net).collect();
        let of_signal = |net: NetId| !is_ground(board, net) && !supplies.contains(&&*board.nets[net.0 as usize].name);
        let vias = |counts: &dyn Fn(NetId) -> bool| board.vias.iter().filter(|via| counts(via.net)).count();
        Self {
            name: name.to_owned(),
            arm,
            open: size.open,
            faults,
            lost,
            watts,
            length: to_mm(size.tracks),
            vias: (vias(&|net| !is_ground(board, net)), vias(&of_signal)),
            sharp: sharp(board),
            seconds,
        }
    }

    fn errors(&self) -> usize {
        self.faults.values().sum()
    }

    /// What is worse than before and may not be.
    pub fn worse_than(&self, before: &Self) -> Vec<String> {
        let mut worse = Vec::new();
        if self.open > before.open {
            worse.push(format!("{}: {} open, and {} before", self.name, self.open, before.open));
        }
        if self.errors() > before.errors() {
            worse.push(format!(
                "{}: {:?}, and {:?} before",
                self.name, self.faults, before.faults
            ));
        }
        if self.lost.is_none() && before.lost.is_some() {
            worse.push(format!(
                "{}: a load isn't joined to its supply, and was before",
                self.name
            ));
        }
        worse
    }
}

/// What the worst load loses, and the watts lost. `None` where the loads can't be solved.
fn power(bench: &Bench, board: &Board) -> Option<((f64, f64), f64)> {
    let setup = &bench.setup;
    let solved =
        Solver::new(&with_stackup(board)).solve(setup, Study::Power, &Aim::default(), &Control::default(), |_| {});
    let power = solved.inspect_err(|why| println!("  no figure: {why:?}")).ok()?.power?;
    let volts = |net: &str| {
        setup
            .sources
            .iter()
            .find(|source| source.from.net == net)
            .map(|source| source.volts)
    };
    let lost = setup.loads.iter().zip(&power.loads).filter_map(|(load, found)| {
        let volts = volts(&load.from.net)?;
        let lost = volts - found.volts;
        Some((lost / volts, lost * 1e3))
    });
    let lost = lost.max_by(|a, b| a.0.total_cmp(&b.0))?;
    Some((lost, power.loss))
}

/// The board with its copper layers evenly through 1.6 mm, where its stackup doesn't have them all.
fn with_stackup(board: &Board) -> Board {
    let has = |id| board.stackup.iter().any(|sheet| sheet.kind == StackKind::Copper(id));
    let mut board = board.clone();
    if board.copper().all(has) {
        return board;
    }
    let sheet = |name: &str, kind, thickness| StackLayer {
        name: name.into(),
        kind,
        thickness,
        material: None,
        colour: None,
        permittivity: None,
        loss_tangent: None,
        roughness: Default::default(),
        spec_frequency: None,
        dielectric_model: Default::default(),
    };
    let between = mm(1.6) / (board.copper().count() as Nm - 1).max(1);
    let copper = board.copper().enumerate().flat_map(|(n, id)| {
        let before = (n > 0).then(|| sheet("Laminate", StackKind::Core, between));
        let copper = sheet(&board.layers[id.0 as usize].name, StackKind::Copper(id), mm(0.035));
        before.into_iter().chain([copper])
    });
    board.stackup = Arc::new(copper.collect());
    board
}

/// Places where two tracks of a net meet at a right angle or a sharper one, and nothing else does.
fn sharp(board: &Board) -> usize {
    let mut ends: HashMap<_, Vec<f64>> = HashMap::new();
    for track in board.tracks.iter() {
        let TrackShape::Line { start, end } = track.shape else {
            continue;
        };
        for (at, to) in [(start, end), (end, start)] {
            let way = ((to.y - at.y) as f64).atan2((to.x - at.x) as f64);
            ends.entry((at, track.layer, track.net))
                .or_default()
                .push(way.to_degrees());
        }
    }
    let is_sharp = |ways: &&Vec<f64>| match ways[..] {
        [a, b] => {
            let apart = (a - b).abs();
            apart.min(360. - apart) < 91.
        }
        _ => false,
    };
    ends.values().filter(is_sharp).count()
}

impl fmt::Display for Figures {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}\t{:?}\t{}\t{}", self.name, self.arm, self.open, self.errors())?;
        match (self.lost, self.watts) {
            (Some((share, millivolts)), Some(watts)) => {
                write!(f, "\t{:.2} % {millivolts:.0} mV\t{watts:.3}", share * 100.)?;
            }
            _ => write!(f, "\t-\t-")?,
        }
        let (vias, signal) = self.vias;
        let kinds: Vec<String> = self.faults.iter().map(|(kind, n)| format!("{kind} {n}")).collect();
        write!(
            f,
            "\t{:.0}\t{vias}\t{signal}\t{}\t{:.0}\t{}",
            self.length,
            self.sharp,
            self.seconds,
            kinds.join(", ")
        )
    }
}
