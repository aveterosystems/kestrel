//! Lines that a clock goes with, such as those of an SD card, and bends for the ones that come out too short for it.
//!
//! Only what the maker of a chip asks for is bent, so most boards need none: at a few centimetres the lines are alike
//! enough by themselves.

use std::{collections::BTreeMap, sync::Arc};

use ecad_connect::{Connectivity, ItemId, signals};
use ecad_edit::Command;
use ecad_model::{Board, NetId, Nm, mm};
use ecad_nets::is_ground;
use ecad_route::{Judge, Target, Tuned, Watch, World, lengthen};

use crate::{Run, names::net_name, words::counted};

/// How far apart the lines of a kind of bus may be, and who says so.
struct Kind {
    /// Words before the last part of their names.
    names: &'static [&'static str],
    apart: Apart,
    source: &'static str,
}

enum Apart {
    Picoseconds(f64),
    Length(f64),
}

const KINDS: [Kind; 2] = [
    Kind {
        names: &["SD", "SDIO", "SDMMC", "MMC", "EMMC"],
        apart: Apart::Picoseconds(50.0),
        source: "AMD UG863",
    },
    Kind {
        names: &["QSPI", "QUADSPI", "OSPI", "OCTOSPI", "FMC", "SDRAM"],
        apart: Apart::Length(10.0),
        source: "ST AN4938",
    },
];
const CLOCKS: [&str; 5] = ["CK", "CLK", "SCK", "SCLK", "SDCLK"];
const LINES: [&str; 5] = ["D", "DQ", "DAT", "DATA", "IO"];

/// The lines of one bus from chip to chip.
pub(super) struct Group {
    name: String,
    kind: &'static Kind,
    lines: Vec<Line>,
}

/// One line, which may go on behind a resistor.
struct Line {
    /// The pads at the two ends of each of its nets.
    stretches: Vec<(NetId, [Vec<ItemId>; 2])>,
}

/// What was bent, and a sentence for each group.
#[derive(Default)]
pub(super) struct Matched {
    pub commands: Vec<Command>,
    pub said: Vec<String>,
    pub left: Vec<String>,
}

/// Makes the short lines of each group just long enough. `is_new` tells the nets that were routed now.
pub(super) fn bend(mut world: Arc<World>, is_new: &dyn Fn(NetId) -> bool, run: &Run) -> Matched {
    let mut matched = Matched::default();
    let groups = groups(world.board());
    let of_now = |group: &&Group| group.lines.iter().flat_map(Line::nets).any(is_new);
    for group in groups.iter().filter(of_now) {
        let Some(lengths) = group.lengths(world.board()) else {
            continue;
        };
        let within = group.kind.within(&world);
        let least = lengths.iter().max().copied().unwrap_or(0) - within;
        let open_before = open(world.board(), run);
        for (line, _) in group.lines.iter().zip(&lengths).filter(|(_, long)| **long < least) {
            let judge = Judge {
                length: &|board, _| line.length(&Connectivity::new(board)).unwrap_or(0),
                will_do: &|board| open(board, run) <= open_before,
            };
            let target = Target {
                least: Some(least as f64),
                aim: least as f64,
                most: Some((least + within) as f64),
            };
            let Some(net) = line.longest(world.board()) else {
                continue;
            };
            let watch = Watch {
                stop: run.watch.stop,
                ..Watch::default()
            };
            let longer = lengthen(&world, net, Tuned::Length, target, judge, watch);
            world = longer.world;
            matched.commands.extend(longer.commands);
            if longer.length < least {
                let short = (run.length)(least - longer.length);
                let name = net_name(world.board(), net);
                matched.left.push(format!(
                    "{name} is {short} too short to match {}: no room for bends",
                    group.name
                ));
            }
        }
        let after = group.lengths(world.board()).unwrap_or(lengths);
        let apart = after.iter().max().unwrap_or(&0) - after.iter().min().unwrap_or(&0);
        matched.said.push(format!(
            "{}: {} {} apart in length, at most {} by {}.",
            group.name,
            counted(group.lines.len(), "line"),
            (run.length)(apart),
            (run.length)(within),
            group.kind.source,
        ));
    }
    matched
}

/// The buses of a board with a clock and at least two data lines between the same two parts.
fn groups(board: &Board) -> Vec<Group> {
    let mut buses: BTreeMap<&str, (&'static Kind, bool, Vec<Vec<NetId>>)> = BTreeMap::new();
    for nets in all_signals(board) {
        for (bus, kind, is_clock) in nets.iter().filter_map(|net| role(&board.nets[net.0 as usize].name)) {
            let entry = buses.entry(bus).or_insert_with(|| (kind, false, Vec::new()));
            entry.1 |= is_clock;
            entry.2.push(nets.clone());
        }
    }
    let with_clock = buses
        .into_iter()
        .filter(|(_, (_, has_clock, lines))| *has_clock && lines.len() >= 3);
    let found = with_clock.filter_map(|(bus, (kind, _, lines))| {
        let ends = ends(board, &lines)?;
        let lines: Option<Vec<Line>> = lines.iter().map(|nets| Line::new(board, nets, ends)).collect();
        Some(Group {
            name: bus.rsplit('/').next().unwrap_or(bus).to_owned(),
            kind,
            lines: lines?,
        })
    });
    found.collect()
}

/// Each net by itself, or with those that a part in series joins to it.
pub(super) fn all_signals(board: &Board) -> Vec<Vec<NetId>> {
    let pads = |net: NetId| {
        let all = board.footprints.iter().flat_map(|part| &part.pads);
        all.filter(|pad| pad.net == net).count()
    };
    // A supply joins nothing, whatever it is called, as it has more pads than a line has.
    let stops = |net: NetId| is_ground(&board.nets[net.0 as usize].name) || pads(net) > 6;
    let mut all: Vec<Vec<NetId>> = signals(board, stops).into_iter().map(|signal| signal.nets).collect();
    let alone = (1..board.nets.len() as u32).map(NetId);
    let alone: Vec<_> = alone
        .filter(|net| !all.iter().flatten().any(|other| other == net))
        .collect();
    all.extend(alone.into_iter().map(|net| vec![net]));
    all
}

/// The bus that a name such as `/MCU_SDIO_D0` belongs to, its kind, and whether it is the clock.
fn role(name: &str) -> Option<(&str, &'static Kind, bool)> {
    let (bus, line) = name.rsplit_once(['_', '.'])?;
    let words = || {
        bus.split(['/', '_', '.'])
            .map(|word| word.trim_end_matches(|c: char| c.is_ascii_digit()))
    };
    let kind = KINDS
        .iter()
        .find(|kind| words().any(|word| kind.names.contains(&word)))?;
    let stem = line.trim_end_matches(|c: char| c.is_ascii_digit());
    let is_data = stem.len() < line.len() && LINES.contains(&stem);
    let is_clock = CLOCKS.contains(&line);
    (is_data || is_clock || line == "CMD").then_some((bus, kind, is_clock))
}

/// The two parts that all lines lead to.
fn ends(board: &Board, lines: &[Vec<NetId>]) -> Option<[usize; 2]> {
    let on = |part: usize, nets: &Vec<NetId>| board.footprints[part].pads.iter().any(|pad| nets.contains(&pad.net));
    let mut on_all = (0..board.footprints.len()).filter(|&part| lines.iter().all(|nets| on(part, nets)));
    let ends = [on_all.next()?, on_all.next()?];
    on_all.next().is_none().then_some(ends)
}

impl Kind {
    /// On the outside of the board, where signals are fastest.
    fn within(&self, world: &World) -> Nm {
        match self.apart {
            Apart::Length(length) => mm(length),
            Apart::Picoseconds(time) => {
                let top = world.board().copper().next().unwrap_or_default();
                // Attoseconds for each nanometre are picoseconds for each millimetre.
                mm(time / world.rules().track_delay(NetId(1), top, mm(0.2)).max(1.0))
            }
        }
    }
}

impl Group {
    /// `None` where one isn't joined by tracks all the way.
    fn lengths(&self, board: &Board) -> Option<Vec<Nm>> {
        let joined = Connectivity::new(board);
        self.lines.iter().map(|line| line.length(&joined)).collect()
    }
}

impl Line {
    /// `None` where its nets don't lead from one end to the other in a row.
    fn new(board: &Board, nets: &[NetId], ends: [usize; 2]) -> Option<Self> {
        let parts = |net: NetId| (0..board.footprints.len()).filter(move |&part| !pads(board, part, net).is_empty());
        let goes_on =
            |part: usize| ends.contains(&part) || nets.iter().filter(|&&net| parts(net).any(|p| p == part)).count() > 1;
        let stretch = |&net: &NetId| {
            let mut ends = parts(net).filter(|&part| goes_on(part));
            let both = [ends.next()?, ends.next()?];
            ends.next()
                .is_none()
                .then(|| (net, both.map(|part| pads(board, part, net))))
        };
        let stretches: Option<Vec<_>> = nets.iter().map(stretch).collect();
        stretches.map(|stretches| Self { stretches })
    }

    fn nets(&self) -> impl Iterator<Item = NetId> {
        self.stretches.iter().map(|(net, _)| *net)
    }

    /// From end to end, without what branches off on the way.
    fn length(&self, joined: &Connectivity) -> Option<Nm> {
        let each = self.stretches.iter().map(|(_, [from, to])| {
            let ways = from.iter().flat_map(|&a| to.iter().map(move |&b| (a, b)));
            ways.filter_map(|(a, b)| joined.length_between(a, b))
                .map(|length| length.total())
                .min()
        });
        each.sum()
    }

    /// Its net with the most room for bends.
    fn longest(&self, board: &Board) -> Option<NetId> {
        let joined = Connectivity::new(board);
        self.nets().max_by_key(|&net| joined.length_of(net).total())
    }
}

fn pads(board: &Board, part: usize, net: NetId) -> Vec<ItemId> {
    let pads = board.footprints[part].pads.iter().enumerate();
    let on = pads.filter(|(_, pad)| pad.net == net);
    on.map(|(pad, _)| ItemId::Pad { footprint: part, pad }).collect()
}

/// How many connections are open once the areas are filled, as a bend may cut one in two.
fn open(board: &Board, run: &Run) -> usize {
    let filled = run.world.filled(board, run.watch.stop);
    filled.map_or(usize::MAX, |world| Connectivity::new(world.board()).lines().count())
}
