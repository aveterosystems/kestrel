//! What to fill, and by which rules.

use ecad_model::{Board, Footprint, LayerId, Nm, Text, Zone};

use crate::items::{Item, Strokes};
use crate::settings::Settings;

/// A board to fill. Everything is borrowed, so a snapshot can be filled while the board changes.
#[derive(Clone, Copy)]
pub struct Job<'a> {
    pub board: &'a Board,
    pub settings: &'a Settings,
    /// How far an area stays from an item. `None` lets them touch.
    ///
    /// It is asked only about things that are not joined to the area, and from several threads.
    pub clearance: &'a (dyn Fn(&Ask) -> Option<Nm> + Sync),
    /// The most `clearance` ever answers. Nothing further from an area than this is looked at.
    pub largest: Nm,
    /// The lines a text on copper is written with, as its variables stand on this board.
    pub strokes: &'a (dyn Fn(&Text, Option<&Footprint>) -> Strokes + Sync),
}

/// A question to the design rules.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    pub area: &'a Zone,
    pub item: Item<'a>,
    pub part: Part,
    pub layer: LayerId,
}

/// Which part of an item copper stays away from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Copper,
    Hole,
    /// The item is part of the board's edge.
    Edge,
}
