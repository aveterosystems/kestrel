//! What is on the pins of a connector, each text at its own pin and all of them in one line along the connector.

use std::sync::Arc;

use ecad_model::{Board, HAlign, LayerId, Nm, Point, Rect, Text, TextStyle};
use ecad_rules::Rules;

use super::body::Body;
use super::caption::{Way, text};
use super::label::Look;

/// How far a row is from its connector, the nearest first.
const GAPS: [Nm; 5] = [250_000, 500_000, 1_000_000, 1_700_000, 2_500_000];
/// Two texts one after the other are at least this far apart, or they read as one word.
const WORDS_APART: Nm = 400_000;
/// Two texts one under the other are at least this far apart.
const LINES_APART: Nm = 50_000;
/// How much further each next place of a staggered text is, and which of those there are.
const STAGGER: Nm = 250_000;
const STAGGERS: std::ops::RangeInclusive<Nm> = 1..=14;
/// Pads that are this near to one line are in it.
const IN_LINE: Nm = 100_000;
/// What it costs to read a row from the right.
const TURNED: f64 = 0.05;
/// What each step away from the connector costs.
const STEP: f64 = 0.15;

/// Where the pads of a connector are.
struct Row {
    /// Whether it runs from left to right.
    is_level: bool,
    /// Each pad with what it says.
    pads: Vec<(Point, Arc<str>)>,
    /// The sides of the connector its texts can stand on: -1 is above or left of it.
    sides: Vec<Nm>,
}

/// The ways to write along a connector. Two rows of pins are written outwards, each on its own side.
pub(super) fn ways(
    rules: &Rules,
    (part, body): (u32, &Body),
    (layer, style): (LayerId, &TextStyle),
    pins: &[(u32, Arc<str>)],
    cost: f64,
) -> Vec<Way> {
    let rows = rows(rules.board(), part, pins);
    let room = body.on(rules.board(), layer);
    let sides = rows.first().map_or(0, |row| row.sides.len());
    let mut ways = Vec::new();
    for (side, is_across) in (0..sides).flat_map(|side| [(side, false), (side, true)]) {
        for (n, gap) in GAPS.into_iter().enumerate() {
            let around = room.grown(gap);
            let texts = |row: &Row| texts(row, row.sides[side], &around, is_across, (layer, style));
            let texts = rows.iter().flat_map(texts).collect();
            let look = Look::of(rules, None, texts, None);
            let Some(look) = look.filter(is_readable) else {
                break;
            };
            let turned = if look.angle == 0.0 { 0.0 } else { TURNED };
            ways.push((look, vec![(Point::ZERO, cost + turned + STEP * n as f64)]));
        }
    }
    ways
}

/// The same for a row where something is in the way of a few pins: for each way to write, for each pin, its text at
/// growing distances from the connector.
pub(super) fn staggered(
    rules: &Rules,
    (part, body): (u32, &Body),
    (layer, style): (LayerId, &TextStyle),
    pins: &[(u32, Arc<str>)],
) -> Vec<Vec<Vec<Text>>> {
    let rows = rows(rules.board(), part, pins);
    let room = body.on(rules.board(), layer);
    let sides = rows.first().map_or(0, |row| row.sides.len());
    let way = |(side, is_across): (usize, bool)| {
        let at = |step: Nm| {
            let around = room.grown(step * STAGGER);
            let texts = |row: &Row| texts(row, row.sides[side], &around, is_across, (layer, style));
            rows.iter().flat_map(texts).collect::<Vec<Text>>()
        };
        let steps: Vec<Vec<Text>> = STAGGERS.map(at).collect();
        let pins = steps.first().map_or(0, Vec::len);
        (0..pins)
            .map(|pin| steps.iter().map(|texts| texts[pin].clone()).collect())
            .collect()
    };
    (0..sides)
        .flat_map(|side| [(side, false), (side, true)])
        .map(way)
        .collect()
}

/// Whether each text still stands in line with its pin, as it doesn't once the connector was moved.
pub(super) fn is_in_line(board: &Board, part: u32, pins: &[(u32, Arc<str>)], now: &[Text]) -> bool {
    let footprint = &board.footprints[part as usize];
    let at = |(pad, _): &(u32, Arc<str>)| {
        footprint
            .pads
            .get(*pad as usize)
            .map(|pad| footprint.place.apply(pad.at))
    };
    let is_level = rows(board, part, pins).first().is_none_or(|row| row.is_level);
    pins.iter().zip(now).all(|(pin, text)| {
        let off = at(pin).map(|at| if is_level { at.x - text.at.x } else { at.y - text.at.y });
        off.is_some_and(|off| off.abs() <= IN_LINE)
    })
}

/// The pads in one line, or in two beside each other. Others have no rows.
fn rows(board: &Board, part: u32, pins: &[(u32, Arc<str>)]) -> Vec<Row> {
    let footprint = &board.footprints[part as usize];
    let place = |(pad, words): &(u32, Arc<str>)| {
        let pad = footprint.pads.get(*pad as usize)?;
        Some((footprint.place.apply(pad.at), words.clone()))
    };
    let pads: Vec<(Point, Arc<str>)> = pins.iter().filter_map(place).collect();
    // All of them count, as a row where only one pin has a name runs somewhere too.
    let all = footprint.pads.iter().map(|pad| footprint.place.apply(pad.at));
    let Rect { min, max } = Rect::around(all);
    if pads.is_empty() || min.x > max.x {
        return Vec::new();
    }
    let is_level = max.x - min.x >= max.y - min.y;
    let across = |at: Point| if is_level { at.y } else { at.x };
    let (first, last) = (across(min), across(max));
    let is_at = |at: Point, line: Nm| (across(at) - line).abs() <= IN_LINE;
    if last - first <= IN_LINE {
        let sides = vec![-1, 1];
        return vec![Row { is_level, pads, sides }];
    }
    let (one, other): (Vec<_>, Vec<_>) = pads.into_iter().partition(|(at, _)| is_at(*at, first));
    if other.iter().any(|(at, _)| !is_at(*at, last)) {
        return Vec::new();
    }
    let row = |(pads, side): (Vec<_>, Nm)| Row {
        is_level,
        pads,
        sides: vec![side],
    };
    let rows = [(one, -1), (other, 1)].into_iter().filter(|(pads, _)| !pads.is_empty());
    rows.map(row).collect()
}

/// The texts of a row on one side of its connector. `is_across` is for texts that run along the row, not away from it.
fn texts(row: &Row, side: Nm, around: &Rect, is_across: bool, (layer, style): (LayerId, &TextStyle)) -> Vec<Text> {
    let is_turned = row.is_level != is_across;
    let angle = if is_turned { 90.0 } else { 0.0 };
    let edge = match (row.is_level, side < 0) {
        (true, true) => around.min.y,
        (true, false) => around.max.y,
        (false, true) => around.min.x,
        (false, false) => around.max.x,
    };
    let out = edge + side * if is_across { style.size.1 / 2 } else { 0 };
    // Read upwards, a text above its connector starts at it. Mirrored, everything runs the other way.
    let starts_here = (side > 0) != row.is_level;
    let h = match (is_across, starts_here != style.mirrored) {
        (true, _) => HAlign::Centre,
        (false, true) => HAlign::Left,
        (false, false) => HAlign::Right,
    };
    let style = TextStyle { h, ..style.clone() };
    let one = |(at, words): &(Point, Arc<str>)| {
        let at = if row.is_level {
            Point::new(at.x, out)
        } else {
            Point::new(out, at.y)
        };
        text(words.clone(), layer, at, angle, &style)
    };
    row.pads.iter().map(one).collect()
}

/// Whether no two texts run together.
pub(super) fn is_readable(look: &Look) -> bool {
    let (x, y) = match look.angle == 0.0 {
        true => (WORDS_APART, LINES_APART),
        false => (LINES_APART, WORDS_APART),
    };
    let room = |r: &Rect| Rect::around([r.min - Point::new(x, y), r.max + Point::new(x, y)]);
    let boxes = &look.boxes;
    let near = |(n, one): (usize, &Rect)| boxes[..n].iter().any(|other| room(one).intersects(other));
    !boxes.iter().enumerate().any(near)
}
