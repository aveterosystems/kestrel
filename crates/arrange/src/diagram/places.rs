//! Where the columns stand on the paper, and how large that has to be.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_model::*;

use super::rows::{EndKey, Rows};
use super::signals::Signals;
use super::wires::Wires;
use crate::layout::frame;
use crate::squares::{Area, Cell, STEP};
use crate::symbols::{SIZE, extent, letters};

/// The least width of a box, about 46 mm, in which a line on what it does reads well.
const NARROWEST: i32 = 36;
/// From a pin to the first upright wire.
const CLEAR: i32 = 3;
/// The height of a row, 2.54 mm.
pub(super) const ROW: i32 = 2;
/// The box of the cover, which stands apart at the lower left.
pub(super) const COVER: Cell = Cell::new(24, 6);
/// What the names above and below a box take.
const NAME: i32 = 3;
/// What the heading takes at the top.
const HEADING: i32 = 6;

const PAPERS: [&str; 5] = ["A4", "A3", "A2", "A1", "A0"];

/// Everything in squares of the paper.
#[derive(Clone, Debug)]
pub(super) struct Places {
    pub paper: Arc<str>,
    pub heading: Cell,
    pub cover: Cell,
    pub boxes: Vec<Area>,
    pub pins: BTreeMap<EndKey, Cell>,
    /// Where the first upright track of each channel is.
    pub first_track: BTreeMap<i32, i32>,
}

/// How wide a text of the usual size is, in squares.
pub(super) fn wide(text: &str) -> i32 {
    let room = extent(text, Point::ZERO, 0.0, &letters(SIZE, HAlign::Left, VAlign::Middle));
    ((room.max.x - room.min.x + STEP - 1) / STEP) as i32
}

/// How wide the boxes of each column are, by what their pins say.
pub(super) fn box_widths(signals: &Signals, rows: &Rows) -> BTreeMap<i32, i32> {
    let mut sides: BTreeMap<(i32, bool), i32> = BTreeMap::new();
    for (key, place) in &rows.pins {
        let end = &signals.all[key.0].ends[key.1];
        let column = rows.column[end.on];
        let most = sides.entry((column, place.channel == column)).or_default();
        *most = (*most).max(wide(&end.name) + 3);
    }
    let side = |column: i32, right: bool| sides.get(&(column, right)).copied().unwrap_or_default();
    let of = |&column: &i32| {
        let names = side(column, false) + side(column, true) + 4;
        (column, names.max(NARROWEST))
    };
    rows.column.iter().map(of).collect()
}

/// Puts everything on the smallest paper that has room for it. `None` if none has.
pub(super) fn places(signals: &Signals, rows: &Rows, wires: &Wires) -> Option<Places> {
    let widths = box_widths(signals, rows);
    let mut left = BTreeMap::new();
    let mut first_track = BTreeMap::new();
    let mut x = 0;
    for (&column, &width) in &widths {
        left.insert(column, x);
        let (before, after) = clear(signals, rows, wires, column);
        first_track.insert(column, x + width + before);
        let tracks = wires.tracks.get(&column).copied().unwrap_or_default();
        x += width + before + (tracks - 1).max(0) * 2 + after;
    }
    let area = |one: usize| {
        let (column, (top, bottom)) = (rows.column[one], rows.boxes[one]);
        Area {
            min: Cell::new(left[&column], top * ROW),
            max: Cell::new(left[&column] + widths[&column], bottom * ROW),
        }
    };
    let boxes: Vec<Area> = (0..signals.boxes.len()).map(area).collect();
    let all = boxes.iter().copied().reduce(Area::union)?;
    let (paper, by) = PAPERS.iter().find_map(|paper| Some((*paper, on_paper(paper, all)?)))?;
    let pins = rows.pins.iter().map(|(key, place)| {
        let on = boxes[signals.all[key.0].ends[key.1].on];
        let is_right = place.channel == rows.column[signals.all[key.0].ends[key.1].on];
        let x = if is_right { on.max.x } else { on.min.x };
        (*key, Cell::new(x, place.row * ROW) + by)
    });
    let inside = frame(ecad_nets::paper(paper)).0;
    Some(Places {
        paper: paper.into(),
        heading: inside.min + Cell::new(1, 3),
        cover: Cell::new(inside.min.x + 1, inside.max.y - COVER.y - NAME),
        pins: pins.collect(),
        boxes: boxes.iter().map(|area| area.moved(by)).collect(),
        first_track: first_track
            .into_iter()
            .map(|(channel, x)| (channel, x + by.x))
            .collect(),
    })
}

/// What stays clear of upright wires at both sides of a channel, with room for the names on its wires.
fn clear(signals: &Signals, rows: &Rows, wires: &Wires, channel: i32) -> (i32, i32) {
    let mut both = (CLEAR, CLEAR);
    for bundle in wires
        .bundles
        .iter()
        .filter(|bundle| bundle.channel == channel && bundle.is_named)
    {
        let Some(&(s, e)) = bundle.pins.first() else { continue };
        let room = name_length(&signals.all[s].name) + 1;
        let is_left = rows.column[signals.all[s].ends[e].on] == channel;
        let side = if is_left { &mut both.0 } else { &mut both.1 };
        *side = (*side).max(room);
    }
    both
}

/// How long a wire has to be for its name.
pub(super) fn name_length(name: &str) -> i32 {
    wide(name) + 2
}

/// How far to move the diagram so that it stands in the middle of the paper, clear of the title block and the cover.
fn on_paper(paper: &str, all: Area) -> Option<Cell> {
    let (inside, title) = frame(ecad_nets::paper(paper));
    let with_names = Area {
        min: all.min - Cell::new(0, NAME),
        max: all.max + Cell::new(0, NAME),
    };
    let size = with_names.size();
    let free = Cell::new(
        inside.max.x - inside.min.x + 1 - size.x,
        inside.max.y - inside.min.y + 1 - HEADING - size.y,
    );
    if free.x < 0 || free.y < 0 {
        return None;
    }
    let cover = Area {
        min: Cell::new(inside.min.x, inside.max.y - COVER.y - 2 * NAME),
        max: Cell::new(inside.min.x + COVER.x + 2, inside.max.y),
    };
    // A little above the middle looks like the middle.
    let highest = inside.min + Cell::new(free.x / 2, HEADING);
    let tries = [free.y / 3, 0].map(|down| highest + Cell::new(0, down) - with_names.min);
    tries.into_iter().find(|by| {
        let there = with_names.moved(*by);
        !there.meets(&title) && !there.meets(&cover)
    })
}
