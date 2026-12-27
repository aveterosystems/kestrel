//! Real boards, the tracks of whose nets are taken away and laid again by a scripted pointer.
#![allow(dead_code)]

pub mod pointer;
pub mod report;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_connect::{Connectivity, ItemId as Copper};
use ecad_edit::Command;
use ecad_kicad::LoadedBoard;
use ecad_model::*;
use ecad_route::*;
use ecad_rules::{ItemId, Rules};

#[path = "../../../check/tests/boards/mod.rs"]
mod boards;
pub use boards::draw;

/// Numbers that are the same on every run.
pub struct Dice(pub u64);

impl Dice {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % limit.max(1)
    }

    /// Up to so far off in each axis.
    pub fn near(&mut self, p: Point, off: Nm) -> Point {
        let mut one = || self.below(2 * off as usize + 1) as Nm - off;
        p + Point::new(one(), one())
    }
}

/// The demo boards with one of the words in `ROUTE_BOARD` in their path, or all.
pub fn demos() -> Vec<PathBuf> {
    let only = std::env::var("ROUTE_BOARD").unwrap_or_default();
    let mut found = Vec::new();
    let mut open = vec![boards::corpus().join("kicad/demos")];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).expect("the corpus") {
            let path = entry.unwrap().path();
            if path.is_dir() {
                open.push(path);
            } else if path.extension().is_some_and(|e| e == "kicad_pcb") {
                found.push(path);
            }
        }
    }
    found.retain(|path| only.split(',').any(|word| path.to_string_lossy().contains(word)));
    found.sort();
    found
}

pub fn number(name: &str, usual: usize) -> usize {
    std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}

/// A board with all that is worked out from it.
pub struct Bench {
    pub loaded: LoadedBoard,
    pub board: Board,
    pub rules: Rules,
    pub joined: Connectivity,
    checked: Checked,
}

impl Bench {
    pub fn load(path: &std::path::Path) -> Self {
        let loaded = ecad_kicad::load_board(path).expect("a board");
        let mut settings = ecad_kicad::load_settings(path, &loaded).expect("settings");
        // Rules from a file of custom rules, for corpus boards that have none of their own.
        if let Ok(file) = std::env::var("ROUTE_RULES") {
            settings.custom_rules = Some(std::fs::read_to_string(file).expect("a rules file").into());
        }
        let board = loaded.board.clone();
        let rules = Rules::new(&board, &settings, draw);
        Self {
            joined: Connectivity::new(&board),
            checked: Checked::new(rules.after(&board), &Progress::default()).expect("not stopped"),
            loaded,
            rules,
            board,
        }
    }

    pub fn go_to(&mut self, board: Board) {
        self.joined.update(&board);
        assert!(self.checked.update(&board, &Progress::default()));
        self.rules = self.rules.after(&board);
        self.board = board;
    }

    pub fn world(&self) -> Arc<World> {
        Arc::new(World::new(Arc::new(self.rules.after(&self.board))))
    }

    pub fn findings(&self) -> Vec<Finding> {
        self.checked.findings()
    }

    /// What the design rule check says about the board as it is, by kind and place.
    pub fn wrong(&self) -> Vec<(Kind, Point)> {
        self.checked.findings().iter().map(|f| (f.kind, f.at)).collect()
    }

    /// Lays a route, and gives what the design rule check says about the new tracks and vias.
    pub fn lay(&mut self, command: &Command) -> Vec<Finding> {
        let outcome = command.on(&self.board).expect("a command that fits");
        self.go_to(outcome.board);
        let is_new = |item: &ItemId| {
            let item = match *item {
                ItemId::Track(n) => ecad_edit::Item::Track(n),
                ItemId::Via(n) => ecad_edit::Item::Via(n),
                _ => return false,
            };
            outcome.change.added.contains(&item)
        };
        let findings = self.checked.findings();
        let found = findings
            .iter()
            .filter(|f| f.items.iter().any(is_new) && !is_about_fill(f, &self.board));
        found.cloned().collect()
    }

    /// The nets with some pads and tracks and no areas.
    pub fn nets(&self) -> Vec<NetId> {
        let mut pads = vec![0; self.board.nets.len()];
        let mut tracks = pads.clone();
        for pad in self.board.footprints.iter().flat_map(|f| &f.pads) {
            pads[pad.net.0 as usize] += 1;
        }
        self.board.tracks.iter().for_each(|t| tracks[t.net.0 as usize] += 1);
        self.board.zones.iter().for_each(|z| pads[z.net.0 as usize] = 0);
        let fits = |n: &usize| *n > 0 && (2..=40).contains(&pads[*n]) && tracks[*n] > 0;
        (0..pads.len()).filter(fits).map(|n| NetId(n as u32)).collect()
    }

    pub fn save(&self, board: &Board, path: &std::path::Path) {
        let written = ecad_kicad::write_board(&self.loaded, board).expect("a board that can be written");
        std::fs::write(path, written.to_bytes()).expect("a folder to save to");
    }

    pub fn pads_of(&self, net: NetId) -> Vec<Copper> {
        let parts = self.board.footprints.iter().enumerate();
        let pads = parts.flat_map(|(footprint, f)| {
            let pads = f.pads.iter().enumerate().filter(move |(_, p)| p.net == net);
            pads.map(move |(pad, _)| Copper::Pad { footprint, pad })
        });
        pads.collect()
    }

    pub fn layers_of(&self, item: Copper) -> LayerSet {
        let board = &self.board;
        match item {
            Copper::Track(n) => [board.tracks[n].layer].into_iter().collect(),
            Copper::Via(n) => board.vias[n].pads,
            Copper::Pad { footprint, pad } => {
                let layers = board.footprints[footprint].pads[pad].layers;
                board.copper().filter(|&layer| layers.contains(layer)).collect()
            }
            _ => board.copper().collect(),
        }
    }

    pub fn without(&self, net: NetId) -> Board {
        let mut board = self.board.clone();
        Arc::make_mut(&mut board.tracks).retain(|t| t.net != net);
        Arc::make_mut(&mut board.vias).retain(|v| v.net != net);
        board
    }
}

/// Areas are filled again after the edit, and then they keep away by themselves. Loose ends are not about room.
fn is_about_fill(finding: &Finding, board: &Board) -> bool {
    let is_filled = |item: &ItemId| match *item {
        ItemId::Zone(n) => board.zones[n as usize].keepout.is_none(),
        _ => false,
    };
    // How long a net is, and how it runs beside its partner, is for the designer to say.
    let is_other = [
        Kind::Unconnected,
        Kind::Length,
        Kind::PairGap,
        Kind::PairUncoupled,
        Kind::Skew,
    ];
    is_other.contains(&finding.kind) || finding.items.iter().any(is_filled)
}

pub struct Timed<T> {
    pub result: T,
    pub time: Duration,
}

/// Measures the time that this thread was at work, as others may be using the machine as well.
pub fn timed<T>(work: impl FnOnce() -> T) -> Timed<T> {
    let start = time_at_work();
    let result = work();
    Timed {
        result,
        time: time_at_work() - start,
    }
}

#[cfg(unix)]
fn time_at_work() -> Duration {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: the clock exists on every system the tests run on, and `now` is there for the whole call.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut now) };
    Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
}

/// Windows counts the work of a thread too coarsely for a single move, so there it is the time that passed.
#[cfg(not(unix))]
fn time_at_work() -> Duration {
    static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed()
}

/// A way from one pad to another through the tracks and vias that are there, as the places and layers that
/// it leads through.
pub fn way_from(bench: &Bench, pad: Copper) -> Option<Vec<pointer::Place>> {
    let mut from: std::collections::HashMap<Copper, Copper> = Default::default();
    let mut open = std::collections::VecDeque::from([pad]);
    while let Some(item) = open.pop_front() {
        for next in bench.joined.joined_to(item) {
            if next == pad || from.contains_key(&next) {
                continue;
            }
            from.insert(next, item);
            match next {
                Copper::Pad { .. } if item != pad => return Some(places(bench, next, &from)),
                Copper::Track(_) | Copper::Via(_) => open.push_back(next),
                _ => {}
            }
        }
    }
    None
}

fn places(bench: &Bench, last: Copper, from: &std::collections::HashMap<Copper, Copper>) -> Vec<pointer::Place> {
    let mut chain = vec![last];
    while let Some(&before) = from.get(chain.last().unwrap()) {
        chain.push(before);
    }
    chain.reverse();
    let mut places: Vec<pointer::Place> = Vec::new();
    for &item in &chain {
        match item {
            Copper::Track(n) => {
                let track = &bench.board.tracks[n];
                let (start, end) = match track.shape {
                    TrackShape::Line { start, end } => (start, end),
                    TrackShape::Arc(arc) => (arc.start, arc.end),
                };
                let at = places.last().map_or(start, |p| p.0);
                let both = if at.distance(start) <= at.distance(end) {
                    [start, end]
                } else {
                    [end, start]
                };
                places.extend(both.map(|p| (p, Some(track.layer))));
            }
            Copper::Via(n) => places.push((bench.board.vias[n].at, places.last().and_then(|p| p.1))),
            Copper::Pad { footprint, pad } => {
                let f = &bench.board.footprints[footprint];
                let p = &f.pads[pad];
                // A via may stand right beside the pad, with nothing between them on the layer of the pad.
                let layers = bench.layers_of(item);
                let last = places.last().and_then(|p| p.1).filter(|&layer| !layers.contains(layer));
                let layer = last.and_then(|_| layers.iter().next());
                places.push((f.place.apply(p.at) + p.offset.rotated(p.angle), layer));
            }
            _ => {}
        }
    }
    places
}
