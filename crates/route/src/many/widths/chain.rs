//! How long the necks of a net are along the copper, from pad to pad and over branches, while its ways are looked for.
//!
//! A neck ends where the track has been as wide as usual for as long as it is wide, in a pad that is as wide as that, and
//! in an area. A narrower pad ends none, but what lies in it counts for nothing.

use std::collections::{BTreeSet, HashMap};

use ecad_model::Nm;

use crate::many::board::grid::{Grid, Place};
use crate::many::nets::task::Line;
use crate::many::search::way::{Step, Way};
use crate::many::widths::web::Web;

/// A step along or down is so many parts long, so that a slanted one is a whole number of them too.
const STRAIGHT: u16 = 12;
const SLANTED: u16 = 17;

/// How long the necks of a net may be, in parts of a step, and after how many steps a wide track ends one.
#[derive(Clone, Copy, Debug)]
pub(in crate::many) struct Longest {
    pub most: u16,
    pub wide: u8,
}

/// How far a search has come along a neck, and for how many steps the track has been wide since.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::many) struct Since {
    pub narrow: u16,
    pub wide: u8,
}

/// What of its own a net has at a place where it may be narrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::many) enum Near {
    Board,
    Pad,
    /// A pad as wide as the usual track, or one that an area is joined to.
    End,
}

impl Longest {
    /// `None` when a net has no necks, or may have them as long as they come.
    pub fn of(line: &Line, grid: &Grid) -> Option<Self> {
        let parts = line.own.longest? * Nm::from(STRAIGHT) / grid.step;
        let wide = (line.usual + grid.step - 1) / grid.step;
        Some(Self {
            most: u16::try_from(parts).unwrap_or(u16::MAX),
            wide: u8::try_from(wide).unwrap_or(u8::MAX),
        })
    }

    /// After a step from one place to another. `None` when the neck gets too long.
    pub fn after(&self, since: Since, is_narrow: bool, is_slanted: bool, (from, to): (Near, Near)) -> Option<Since> {
        if to == Near::End {
            return Some(Since::default());
        }
        if !is_narrow {
            let wide = since.wide.saturating_add(1);
            let is_over = since.narrow == 0 || wide >= self.wide;
            return Some(if is_over {
                Since::default()
            } else {
                Since { wide, ..since }
            });
        }
        let narrow = since.narrow.saturating_add(length(is_slanted, (from, to)));
        (narrow <= self.most).then_some(Since { narrow, wide: 0 })
    }
}

fn length(is_slanted: bool, (from, to): (Near, Near)) -> u16 {
    match (from, to, is_slanted) {
        (Near::Pad, Near::Pad, _) => 0,
        (_, _, true) => SLANTED,
        (_, _, false) => STRAIGHT,
    }
}

/// A piece of the line, or a place of a way outside all pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Node {
    Piece(usize),
    Place(Place),
}

/// The necks of ways that are laid. Places on none of them are as good as on wide copper.
#[derive(Clone, Debug, Default)]
pub(in crate::many) struct Necks {
    known: HashMap<Node, usize>,
    web: Web,
    /// How far the farthest end of its neck is from each.
    far: Vec<u16>,
}

impl Necks {
    pub fn new(line: &Line, grid: &Grid, ways: &[Way]) -> Self {
        let mut necks = Self::default();
        ways.iter().for_each(|way| necks.add(line, grid, way));
        necks
    }

    /// How long the neck at a place is already, counted from there.
    pub fn at(&self, line: &Line, place: Place) -> u16 {
        if self.known.is_empty() {
            return 0;
        }
        self.known.get(&node(line, place)).map_or(0, |&n| self.far[n])
    }

    pub fn add(&mut self, line: &Line, grid: &Grid, way: &Way) {
        let Some(longest) = Longest::of(line, grid) else { return };
        let is_narrow = |pair: &[Step]| pair[0].is_narrow() || pair[1].is_narrow();
        let mut touched = Vec::new();
        let pairs: Vec<&[Step]> = way.0.windows(2).collect();
        for run in pairs.chunk_by(|a, b| is_narrow(a) == is_narrow(b)) {
            let (Some(first), Some(last)) = (run.first(), run.last()) else {
                continue;
            };
            if is_narrow(first) {
                for pair in run {
                    let (from, to) = (pair[0].place(), pair[1].place());
                    let (a, b) = (self.node(line, from), self.node(line, to));
                    let long = match grid.split(from).0 == grid.split(to).0 && from != to {
                        true => length(is_slanted(grid, from, to), (line.near(from), line.near(to))),
                        false => 0,
                    };
                    self.web.link(a, b, u32::from(long));
                    touched.push(a);
                }
                continue;
            }
            let ends = [first[0].place(), last[1].place()].map(|place| self.node(line, place));
            if run.len() >= usize::from(longest.wide) {
                ends.into_iter().for_each(|n| self.web.end(n));
            } else {
                self.web.link(ends[0], ends[1], 0);
            }
            touched.extend(ends);
        }
        self.measure(touched);
    }

    fn node(&mut self, line: &Line, place: Place) -> usize {
        let node = node(line, place);
        if let Some(&n) = self.known.get(&node) {
            return n;
        }
        let n = self.web.add();
        if matches!(node, Node::Piece(piece) if line.ends_necks(piece)) {
            self.web.end(n);
        }
        self.far.push(0);
        self.known.insert(node, n);
        n
    }

    /// Measures the necks that these are on anew.
    fn measure(&mut self, touched: Vec<usize>) {
        let mut left: BTreeSet<usize> = touched.into_iter().collect();
        while let Some(first) = left.pop_first() {
            if self.web.is_end(first) {
                self.far[first] = 0;
                // What it ended lies beside it.
                let beside = self.web.beside(first);
                left.extend(beside.filter(|&n| !self.web.is_end(n) && self.far[n] > 0));
                continue;
            }
            let [one, other] = self.web.neck_of(first);
            for (n, (long, _)) in one.into_iter().filter(|(n, _)| !self.web.is_end(*n)) {
                left.remove(&n);
                let long = long.max(other.get(&n).map_or(0, |(long, _)| *long));
                self.far[n] = u16::try_from(long).unwrap_or(u16::MAX);
            }
        }
    }
}

fn node(line: &Line, place: Place) -> Node {
    line.piece_at(place).map_or(Node::Place(place), Node::Piece)
}

fn is_slanted(grid: &Grid, a: Place, b: Place) -> bool {
    let ((_, ax, ay), (_, bx, by)) = (grid.split(a), grid.split(b));
    ax != bx && ay != by
}
