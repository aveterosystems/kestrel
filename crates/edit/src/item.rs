//! What a command can be about.

use ecad_model::{Board, Point, Source, Text};

use crate::groups::is_in_locked;

/// Something on a board, by its place in the list it is in. The names are those the drawing uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    Track(u32),
    Via(u32),
    Zone(u32),
    Footprint(u32),
    /// A shape or text of the board itself.
    Shape(u32),
    Text(u32),
    /// A footprint and a property of it that is drawn, such as its reference. It can be moved and turned
    /// alone. A [`crate::Change`] speaks of the footprint instead.
    Property(u32, u32),
}

/// Sideways or up and down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

impl Axis {
    pub(crate) fn of(self, p: Point) -> i64 {
        match self {
            Self::X => p.x,
            Self::Y => p.y,
        }
    }

    pub(crate) fn shift(self, by: i64) -> Point {
        match self {
            Self::X => Point::new(by, 0),
            Self::Y => Point::new(0, by),
        }
    }
}

impl Item {
    /// Whether the board has it.
    pub fn is_on(self, board: &Board) -> bool {
        let has = |n: u32, len: usize| (n as usize) < len;
        match self {
            Self::Track(n) => has(n, board.tracks.len()),
            Self::Via(n) => has(n, board.vias.len()),
            Self::Zone(n) => has(n, board.zones.len()),
            Self::Footprint(n) => has(n, board.footprints.len()),
            Self::Shape(n) => has(n, board.shapes.len()),
            Self::Text(n) => has(n, board.texts.len()),
            Self::Property(..) => self.property(board).is_some(),
        }
    }

    /// Whether it is locked by itself or with a group it is in. The texts of a locked part are not locked with it, so
    /// that they can still be put where they fit.
    pub fn is_locked(self, board: &Board) -> bool {
        let in_group =
            || !matches!(self, Self::Property(..)) && self.src(board).is_some_and(|n| is_in_locked(board, n));
        self.is_locked_alone(board) || in_group()
    }

    pub(crate) fn is_locked_alone(self, board: &Board) -> bool {
        let marked = |src: Source| src.is_some_and(|n| board.locked.contains(&n));
        match self {
            Self::Track(n) => board.tracks[n as usize].locked,
            Self::Via(n) => board.vias[n as usize].locked,
            Self::Zone(n) => board.zones[n as usize].locked,
            Self::Footprint(n) => board.footprints[n as usize].locked,
            Self::Shape(_) | Self::Text(_) => marked(self.src(board)),
            Self::Property(..) => self.property(board).is_some_and(|t| marked(t.src)),
        }
    }

    pub(crate) fn src(self, board: &Board) -> Source {
        match self {
            Self::Track(n) => board.tracks[n as usize].src,
            Self::Via(n) => board.vias[n as usize].src,
            Self::Zone(n) => board.zones[n as usize].src,
            Self::Footprint(n) => board.footprints[n as usize].src,
            Self::Shape(n) => board.shapes[n as usize].src,
            Self::Text(n) => board.texts[n as usize].src,
            Self::Property(..) => self.property(board).and_then(|t| t.src),
        }
    }

    /// The text of a property, if it has a place on the board.
    pub(crate) fn property(self, board: &Board) -> Option<&Text> {
        let Self::Property(f, p) = self else { return None };
        let part = board.footprints.get(f as usize)?;
        part.properties.get(p as usize)?.text.as_ref()
    }
}
