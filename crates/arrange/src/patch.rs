//! A piece of the drawing that is finished in itself and can still be put anywhere.

use std::sync::Arc;

use ecad_model::Point;

use crate::squares::{Area, Cell};
use crate::symbols::{Mark, Outline};

/// Symbols with their wires and flags, around a place of their own.
#[derive(Clone, Debug, Default)]
pub(crate) struct Patch {
    pub symbols: Vec<Placed>,
    pub marks: Vec<Mark>,
    /// The corners of each wire.
    pub wires: Vec<Vec<Cell>>,
    pub texts: Vec<(Words, Point)>,
    /// The frames of its blocks.
    pub frames: Vec<Area>,
    /// All that it covers.
    pub solid: Vec<Area>,
}

/// A text of a drawing.
#[derive(Clone, Debug)]
pub(crate) enum Words {
    /// The title of a group.
    Title(Arc<str>),
    /// The notes of a group, in lines.
    Note(Arc<str>),
    /// One of the sheet that has to move, by its place there.
    Old(usize),
}

/// A symbol on squared paper.
#[derive(Clone, Debug)]
pub(crate) struct Placed {
    /// A place in [`Circuit::pieces`](crate::circuit::Circuit::pieces).
    pub piece: usize,
    pub at: Cell,
    pub outline: Arc<Outline>,
}

impl Patch {
    /// The crossings from its first corner to its last.
    pub fn area(&self) -> Area {
        let wires = self.wires.iter().flatten().copied();
        let marks = self.marks.iter().map(|mark| Cell::near(mark.at));
        let covered = Area::around(wires.chain(marks));
        self.solid.iter().fold(covered, |all, area| all.union(*area))
    }

    /// Each piece of what it covers, with its wires.
    pub fn rooms(&self) -> impl Iterator<Item = Area> {
        let wires = self.wires.iter().flat_map(|path| path.windows(2));
        wires
            .map(|two| Area::around(two.iter().copied()))
            .chain(self.solid.iter().copied())
    }

    pub fn moved(mut self, by: Cell) -> Self {
        let far: Point = by.point();
        self.symbols.iter_mut().for_each(|s| s.at = s.at + by);
        self.marks.iter_mut().for_each(|m| m.at = m.at + far);
        self.wires.iter_mut().flatten().for_each(|c| *c = *c + by);
        self.texts.iter_mut().for_each(|t| t.1 = t.1 + far);
        self.frames.iter_mut().for_each(|a| *a = a.moved(by));
        self.solid.iter_mut().for_each(|a| *a = a.moved(by));
        self
    }

    pub fn add(&mut self, other: Self) {
        self.symbols.extend(other.symbols);
        self.marks.extend(other.marks);
        self.wires.extend(other.wires);
        self.texts.extend(other.texts);
        self.frames.extend(other.frames);
        self.solid.extend(other.solid);
    }
}
