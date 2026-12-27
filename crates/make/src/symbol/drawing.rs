//! Where the pins of a unit stand, and the body round them.

use ecad_model::*;

use super::{pin::Known, sides::Sides};

/// From pin to pin, by KLC S4.1.
const STEP: Nm = 2_540_000;
/// The height of every text, by KLC S3.2.
const LETTERS: Nm = 1_270_000;
/// Between the edge of the body and the names in it, by KLC S3.6.
const OFFSET: Nm = 508_000;
/// The line of the body, by KLC S3.3.
const LINE: Nm = 254_000;
/// Between two names that are across from each other.
const APART: Nm = 1_270_000;

/// Draws one unit.
pub(super) fn unit(sides: &Sides, unit: u32) -> UnitDef {
    let length = pin_length(sides);
    let rows = rows(sides);
    let first = -((rows - 1) / 2) * STEP;
    let half = half_width(sides, length);
    let (top, bottom) = ends(sides, length, (first, first + (rows - 1) * STEP));
    let mut pins = vec![];
    for (slots, x, angle) in [(&sides.left, -half - length, 0.), (&sides.right, half + length, 180.)] {
        let placed = slots
            .iter()
            .zip(0..)
            .filter_map(|(slot, row)| Some((slot.as_ref()?, row)));
        pins.extend(placed.map(|(known, row)| pin(known, Point::new(x, first + row * STEP), angle, length)));
    }
    for (all, y, angle) in [(&sides.top, top - length, 270.), (&sides.bottom, bottom + length, 90.)] {
        let placed = all.iter().zip(across(all));
        pins.extend(placed.map(|(known, x)| pin(known, Point::new(x, y), angle, length)));
    }
    pins.extend(absent(sides, rows, first, half));
    UnitDef {
        unit,
        body: 1,
        shapes: vec![outline(Point::new(-half, top), Point::new(half, bottom))],
        texts: vec![],
        pins,
    }
}

/// The body of a unit: the box round what is drawn of it.
pub(super) fn body(unit: &UnitDef) -> Option<Rect> {
    let mut all = Rect::EMPTY;
    for shape in &unit.shapes {
        shape.kind.clone().each_point(|point| all.add(*point));
    }
    (!all.is_empty()).then_some(all)
}

/// A pin that joins nothing on the edge of the body, where no wire comes near it, for each row that is free.
fn absent(sides: &Sides, rows: Nm, first: Nm, half: Nm) -> impl Iterator<Item = PinDef> {
    let free = |used: usize, x: Nm, angle: f64| (used as Nm..rows).rev().map(move |row| (x, row, angle));
    let places = free(sides.right.len(), half, 180.).chain(free(sides.left.len(), -half, 0.));
    let pins = sides.absent.iter().flat_map(|pin| {
        // They are never stacked, as each may be joined to something else inside.
        pin.numbers.iter().map(|number| Known {
            numbers: vec![number.clone()],
            ..pin.clone()
        })
    });
    pins.zip(places).map(move |(known, (x, row, angle))| PinDef {
        visible: false,
        ..pin(&known, Point::new(x, first + row * STEP), angle, STEP)
    })
}

fn rows(sides: &Sides) -> Nm {
    let (left, right) = (sides.left.len(), sides.right.len());
    let absent: usize = sides.absent.iter().map(|pin| pin.numbers.len()).sum();
    left.max(right).max((left + right + absent).div_ceil(2)).max(1) as Nm
}

/// As long as the longest number needs, and all the same. Several on one pin have brackets round them.
fn pin_length(sides: &Sides) -> Nm {
    let rows = sides.left.iter().chain(&sides.right).flatten();
    let all = rows.chain(&sides.top).chain(&sides.bottom);
    let letters = |pin: &Known| {
        let lines = pin.lines();
        let longest = lines.iter().map(|line| line.chars().count()).max().unwrap_or(0);
        longest + if lines.len() > 1 { 2 } else { 0 }
    };
    match all.map(letters).max().unwrap_or(0) {
        0..=2 => STEP,
        3 => STEP * 3 / 2,
        4..=5 => STEP * 2,
        _ => STEP * 3,
    }
}

/// Half the width of the body: room for the names at both sides, and between them for those from above and below.
fn half_width(sides: &Sides, length: Nm) -> Nm {
    let widest = |slots: &[Option<Known>]| slots.iter().flatten().map(known_width).max().unwrap_or(0);
    let names = widest(&sides.left).max(widest(&sides.right));
    let columns = [&sides.top, &sides.bottom].map(|all| reach(all) + LETTERS);
    let between = columns[0].max(columns[1]).max(APART / 2);
    on_grid((names + OFFSET + between).max(2 * STEP), length)
}

/// The top and bottom of the body, for rows between two heights. Names from above and below need room too.
fn ends(sides: &Sides, length: Nm, (first, last): (Nm, Nm)) -> (Nm, Nm) {
    let longest = |all: &[Known]| all.iter().map(known_width).max().unwrap_or(0);
    let names = longest(&sides.top) + longest(&sides.bottom) + 2 * OFFSET + APART;
    let (mut up, mut down) = (on_grid(STEP - first, length), on_grid(last + STEP, length));
    while up + down < names {
        match up <= down {
            true => up += STEP,
            false => down += STEP,
        }
    }
    // KLC S3.1: half a step off the middle is only fair for small ones.
    if up + down > 8 * STEP {
        (up, down) = (up.max(down), up.max(down));
    }
    (-up, down)
}

/// The least that is no less than `half` and has the ends of pins of this length on the grid.
fn on_grid(half: Nm, length: Nm) -> Nm {
    (half + length + STEP - 1).div_euclid(STEP) * STEP - length
}

/// How many steps a pin needs besides its own for its numbers, which stand one over the other beside it when there
/// are several, 1.3 times their height apart.
pub(super) fn extra_steps(pin: &Known) -> usize {
    match pin.lines().len() as Nm {
        0..=1 => 0,
        lines => (lines * LETTERS * 13 / 10 / STEP) as usize,
    }
}

/// Places in a row round the middle, each with room at its left for its numbers.
fn across(pins: &[Known]) -> Vec<Nm> {
    let ends = pins.iter().scan(0, |end, pin| {
        *end += extra_steps(pin) as Nm + 1;
        Some(*end - 1)
    });
    let ends: Vec<Nm> = ends.collect();
    let count = ends.last().map_or(0, |last| last + 1);
    let is_plain = count == pins.len() as Nm;
    let place = |n: Nm| match n - count / 2 {
        // An even number of pins leaves the middle free, so that it looks the same from both sides.
        n if is_plain && count % 2 == 0 && n >= 0 => n + 1,
        n => n,
    };
    ends.into_iter().map(|n| place(n) * STEP).collect()
}

/// How far a row of pins with their numbers is from the middle.
fn reach(pins: &[Known]) -> Nm {
    let first = pins.first().map_or(0, |pin| extra_steps(pin) as Nm) * STEP;
    let places = across(pins);
    let left = places.first().map_or(0, |x| first - x);
    left.max(places.last().copied().unwrap_or(0))
}

fn known_width(pin: &Known) -> Nm {
    name_width(&pin.name, LETTERS)
}

pub(super) fn name_width(name: &str, size: Nm) -> Nm {
    let style = TextStyle {
        size: (size, size),
        thickness: None,
        bold: false,
        italic: false,
        mirrored: false,
        h: HAlign::Left,
        v: VAlign::Middle,
        face: None,
    };
    match name {
        "~" => 0,
        name => ecad_text::width(name, &style).max(0.) as Nm,
    }
}

pub(super) fn pin(known: &Known, at: Point, angle: f64, length: Nm) -> PinDef {
    PinDef {
        kind: known.kind,
        shape: PinShape::Line,
        at,
        angle,
        length,
        name: known.name.as_str().into(),
        number: known.number().into(),
        name_size: LETTERS,
        number_size: LETTERS,
        visible: true,
    }
}

fn outline(a: Point, b: Point) -> SchShape {
    SchShape {
        kind: ShapeKind::Rect { a, b, radius: 0 },
        width: LINE,
        style: LineStyle::Solid,
        fill: SchFill::Background,
        colour: None,
        src: None,
    }
}
