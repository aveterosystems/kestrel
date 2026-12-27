//! Bending tracks until nets are as long as each other, or as long as asked.

use std::sync::{Arc, atomic::Ordering};

use ecad_connect::Connectivity;
use ecad_edit::Command;
use ecad_model::{Board, NetId, Nm};
use ecad_route::{Judge, Target, Tuned, Watch, World, lengthen};
use serde_json::{Value, json};

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    ground,
    names::net_name,
    pairs::Halves,
    words::{counted, listed},
};

/// Which nets, and how near each other they are to be.
#[derive(Clone, Debug, PartialEq)]
pub struct Matching {
    /// The halves of one pair are matched to each other from part to part. The halves of a pair among others get longer
    /// together.
    pub nets: Vec<NetId>,
    /// `None` takes the longest of them.
    pub length: Option<Nm>,
    pub within: Nm,
}

impl Matching {
    /// As KiCad's tuner takes it where no rule says anything, `DEFAULT_LENGTH_TOLERANCE` in its `pns_meander.cpp`.
    pub const WITHIN: Nm = 100_000;

    /// How long a net counts as. Half of a pair goes from part to part, without what branches off on the way.
    pub fn length_of(board: &Board, joined: &Connectivity, net: NetId, mate: Option<NetId>) -> Nm {
        let halves = mate.and_then(|mate| Halves::of(board, joined, [net, mate]));
        halves.map_or_else(|| joined.length_of(net).total(), |halves| halves.lengths[0])
    }
}

pub(crate) const KIND: Kind = Kind {
    name: "match_lengths",
    about: "Bends the tracks of routed nets until they are as long as the longest of them, or as length_mm. The two halves \
            of a pair are matched to each other.",
    takes: || {
        json!({
            "nets": { "type": "array", "items": { "type": "string" } },
            "length_mm": { "type": "number" },
            "within_mm": { "type": "number", "description": "Default 0.1." },
        })
    },
    needs: &["nets"],
    verbs: ("Matching", "Matched", "Couldn't match"),
    object: "lengths",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let length = match given.given["length_mm"] {
        Value::Null => None,
        _ => Some(given.length("length_mm", 0, 0.1..=10_000.0)?),
    };
    Ok(Action::MatchLengths(Matching {
        nets: given.nets("nets")?,
        length,
        within: given.length("within_mm", Matching::WITHIN, 0.001..=100.0)?,
    }))
}

/// One net, or a pair whose halves get longer together.
struct Line {
    net: NetId,
    mate: Option<NetId>,
    what: Tuned,
    length: Nm,
}

pub(crate) fn run(matching: &Matching, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let joined = Connectivity::new(board);
    if let Some(open) = matching.nets.iter().find(|net| joined.missing_on(**net) > 0) {
        return Err(format!("Route {} first.", net_name(board, *open)));
    }
    let mut lines = lines(matching, run.world)?;
    let longest = lines.iter().map(|line| line.length).max().unwrap_or(0);
    let aim = matching.length.unwrap_or(longest);
    let (within, aims) = (matching.within as f64, aim as f64);
    let target = Target {
        least: Some(aims - within),
        aim: aims,
        most: Some(aims + within),
    };
    let open_before = open(board, run);
    let watch = Watch {
        stop: run.watch.stop,
        progress: None,
    };
    let mut world: Arc<World> = run.world.clone();
    let mut commands: Vec<Command> = Vec::new();
    for line in &mut lines {
        let judge = Judge {
            length: &|board, _| length(board, line),
            will_do: &|board| open(board, run) <= open_before,
        };
        let longer = lengthen(&world, line.net, line.what, target, judge, watch);
        line.length = longer.length;
        world = longer.world;
        commands.extend(longer.commands);
    }
    if watch.stop.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
        return Err("Stopped. Nothing was changed.".into());
    }
    let left: Vec<String> = lines
        .iter()
        .filter(|line| (line.length - aim).abs() > matching.within)
        .map(|line| line.left(board, aim, run))
        .collect();
    if commands.is_empty() && !left.is_empty() {
        return Err(format!("{}.", left.join(". ")));
    }
    Ok(Done {
        said: said(&lines, (commands.len(), left.is_empty()), aim, board, run),
        commands,
        left,
        ..Done::default()
    })
}

/// How many connections are open once the areas are filled, as bends may cut one in two or leave behind what met the
/// track part way.
fn open(board: &Board, run: &Run) -> usize {
    let filled = ground::filled(run.world.rules(), board, run.watch);
    filled.map_or(usize::MAX, |world| Connectivity::new(world.board()).lines().count())
}

/// The nets with how long each is now.
fn lines(matching: &Matching, world: &World) -> Result<Vec<Line>, String> {
    let (board, nets) = (world.board(), &matching.nets);
    let mate = |net: NetId| {
        world
            .rules()
            .pair(net)
            .map(|pair| pair.other)
            .filter(|other| nets.contains(other))
    };
    let is_one_pair = nets.len() == 2 && mate(nets[0]).is_some();
    if is_one_pair && matching.length.is_none() {
        let joined = Connectivity::new(board);
        let halves = Halves::of(board, &joined, [nets[0], nets[1]]);
        halves.ok_or("Both halves have to lead from one part to another.")?;
    }
    let mut lines: Vec<Line> = Vec::new();
    for &net in nets {
        let (mate, what) = match mate(net) {
            Some(mate) if is_one_pair && matching.length.is_none() => (Some(mate), Tuned::Skew),
            Some(mate) if lines.iter().any(|line| line.net == mate) => continue,
            Some(mate) => (Some(mate), Tuned::Pair),
            None => (None, Tuned::Length),
        };
        let mut line = Line {
            net,
            mate,
            what,
            length: 0,
        };
        line.length = length(board, &line);
        lines.push(line);
    }
    match (lines.len(), matching.length) {
        (0, _) => Err("Give the nets to match.".into()),
        (1, None) => Err("Give several nets to match, or a length.".into()),
        _ => Ok(lines),
    }
}

/// Halves that get longer together count as long as they are on average.
fn length(board: &Board, line: &Line) -> Nm {
    let joined = Connectivity::new(board);
    let long = |net, mate| Matching::length_of(board, &joined, net, mate);
    match (line.mate, line.what) {
        (Some(mate), Tuned::Pair) => (long(line.net, Some(mate)) + long(mate, Some(line.net))) / 2,
        (mate, _) => long(line.net, mate),
    }
}

/// Such as "Matched SCK, MOSI, MISO to 42.1 mm: 0.03 mm apart, bends in 3 places."
fn said(lines: &[Line], (places, all_fit): (usize, bool), aim: Nm, board: &Board, run: &Run) -> String {
    let verb = if all_fit { "Matched" } else { "Partly matched" };
    let names = listed(lines.iter().map(|line| line.name(board)), 6);
    let lengths = || lines.iter().map(|line| line.length);
    let apart = lengths().max().unwrap_or(0) - lengths().min().unwrap_or(0);
    let bends = match places {
        0 => "no bends needed".to_owned(),
        _ => format!("bends in {}", counted(places, "place")),
    };
    let apart = match lines.len() {
        1 => format!("now {}", (run.length)(lines[0].length)),
        _ => format!("{} apart", (run.length)(apart)),
    };
    format!("{verb} {names} to {}: {apart}, {bends}.", (run.length)(aim))
}

impl Line {
    fn name(&self, board: &Board) -> String {
        let name = net_name(board, self.net);
        match (self.mate, self.what) {
            (Some(mate), Tuned::Pair) => format!("{name} with {}", net_name(board, mate)),
            _ => name,
        }
    }

    /// Such as "MISO is 2.1 mm short, with no room for more bends".
    fn left(&self, board: &Board, aim: Nm, run: &Run) -> String {
        let (name, off) = (self.name(board), (run.length)((self.length - aim).abs()));
        match self.length < aim {
            true => format!("{name} is {off} short, with no room for more bends"),
            false => format!("{name} is {off} longer than that: route it a shorter way"),
        }
    }
}
