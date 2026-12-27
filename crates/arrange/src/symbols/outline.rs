//! A part that has no place yet: every way to turn it, with the room it takes.

use ecad_model::*;

use super::body::{Body, stand_in};
use super::fields::{Looks, Shown, looks};
use crate::squares::{Area, Cell, STEP, Way};

/// The room around texts, besides what everything has. Two texts that cover neighbouring crossings are twice as far
/// apart as this makes them, less one step of the grid, and mustn't be read as one.
pub(super) const ROOM: Nm = 650_000;

/// How a symbol is turned: anticlockwise in quarters, and then left and right change places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Turn {
    pub quarters: u8,
    pub flipped: bool,
}

impl Turn {
    pub const ALL: [Self; 8] = {
        let mut all = [Self {
            quarters: 0,
            flipped: false,
        }; 8];
        let mut n = 0;
        while n < 8 {
            all[n] = Self {
                quarters: n as u8 % 4,
                flipped: n >= 4,
            };
            n += 1;
        }
        all
    };

    pub fn angle(self) -> f64 {
        f64::from(self.quarters) * 90.0
    }

    pub fn mirror(self) -> Mirror {
        if self.flipped { Mirror::Y } else { Mirror::None }
    }
}

/// A symbol turned one way, with its fields in one of their places. Areas are around a crossing of the grid that
/// stands for its place.
#[derive(Clone, Debug)]
pub(crate) struct Outline {
    pub turn: Turn,
    /// From that crossing to the place of the symbol, so that its pins are on the grid.
    pub offset: Point,
    pub fields: Looks,
    /// How many better places there are for the fields.
    pub rank: usize,
    /// What nothing else may lie on, and no wire run through.
    pub solid: Vec<Area>,
    pub pins: Vec<OutlinePin>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct OutlinePin {
    pub at: Point,
    /// `None` when the pin is not on the grid.
    pub cell: Option<Cell>,
    pub way: Way,
}

impl Outline {
    /// The crossings that it covers, with its pins.
    pub fn area(&self) -> Area {
        let pins = self.pins.iter().map(|pin| Cell::near(pin.at));
        self.solid.iter().fold(Area::around(pins), |all, area| all.union(*area))
    }
}

/// A symbol in each of these turns with its fields in each of their places. `texts` are the fields.
pub(crate) fn outlines(def: &SymbolDef, unit: u32, body: u32, texts: &[Shown], turns: &[Turn]) -> Vec<Outline> {
    let mut all = Vec::new();
    for &turn in turns {
        let at = |place: Point| Body::of(&stand_in(place, turn.angle(), turn.mirror(), body), def, unit);
        let offset = to_grid(&at(Point::ZERO));
        let body = at(offset);
        let first = all.len();
        let looks = looks(&body, texts);
        let last = looks.len() - 1;
        for (rank, fields) in looks.into_iter().enumerate() {
            let rooms: Vec<Rect> = std::iter::zip(&fields, texts)
                .filter_map(|(spot, text)| Some(spot.as_ref()?.room(text)))
                .collect();
            let is_only = rank == last && all.len() == first;
            if !is_only && rooms.iter().any(|room| is_covered(&body, room)) {
                continue;
            }
            all.push(outline(&body, turn, offset, fields, rank, &rooms));
        }
    }
    all
}

fn is_covered(body: &Body, room: &Rect) -> bool {
    let meets = |r: &Rect| !r.is_empty() && r.intersects(room);
    meets(&body.shapes) || body.pins.iter().any(|pin| meets(&pin.room))
}

fn outline(body: &Body, turn: Turn, offset: Point, fields: Looks, rank: usize, rooms: &[Rect]) -> Outline {
    let bodies = body.pins.iter().map(|pin| pin.room).chain([body.shapes]);
    let solid = bodies
        .filter(|r| !r.is_empty())
        .chain(rooms.iter().map(|room| room.grown(ROOM)));
    let pins = body.pins.iter().map(|pin| OutlinePin {
        at: pin.at,
        cell: Cell::at(pin.at),
        way: pin.way,
    });
    Outline {
        turn,
        offset,
        fields,
        rank,
        solid: solid.map(Area::under).filter(|area| !area.is_empty()).collect(),
        pins: pins.collect(),
    }
}

/// How far to move a symbol so that as many pins as possible are on the grid.
fn to_grid(body: &Body) -> Point {
    let off = |v: Nm| (v + STEP / 2).rem_euclid(STEP) - STEP / 2;
    let offs: Vec<Point> = body
        .pins
        .iter()
        .map(|pin| Point::new(-off(pin.at.x), -off(pin.at.y)))
        .collect();
    let count = |by: &Point| offs.iter().filter(|other| *other == by).count();
    let best = offs.iter().rev().max_by_key(|by| count(by));
    best.copied().unwrap_or(Point::ZERO)
}
