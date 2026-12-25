//! Plain resistors, potentiometers and capacitors in sizes of somebody's own, lying either way.
//!
//! KiCad's older symbols are larger than those of today, and many companies draw their own.

use ecad_model::*;

use super::{
    kinds::{Kind, Marks, Pin},
    matching::{Line, Part, TOLERANCE, summary},
    strokes::{bow, path, upright, zigzag},
};

/// How often the width of a resistor goes into its length, from the least to the most.
const LONG: [f64; 2] = [1.5, 5.0];
/// The same for the gap and the plates of a capacitor.
const APART: [f64; 2] = [0.15, 0.5];

/// The most lines there are in the arrow or bar of a potentiometer.
const ARROW: usize = 6;

/// The symbol as the sizes of its drawing would have it, in both styles. Whether it is drawn like that is still to be
/// checked.
// shortcut: a zigzag or bent plate of another size than KiCad's stays as drawn, measure those as well once someone
// has a library of them.
pub(super) fn kind(def: &SymbolDef, reference: &str, shapes: &[Vec<Part>]) -> Option<Kind> {
    let pins: Vec<&PinDef> = def.units.iter().flat_map(|unit| &unit.pins).collect();
    let letters = reference.trim_end_matches(|c: char| c.is_ascii_digit() || c == '?');
    let (kind, frame) = match (letters, &pins[..]) {
        ("R", [a, b]) => {
            let frame = Frame::between(a, b)?;
            (resistor("R", &frame, &frame.lines(shapes.iter().flatten())?)?, frame)
        }
        ("C", [a, b]) => {
            let frame = if &*b.number == "1" {
                Frame::between(b, a)
            } else {
                Frame::between(a, b)
            }?;
            (capacitor(&frame, shapes, usual_width(def))?, frame)
        }
        ("R" | "RV" | "VR", [a, b, c]) => {
            let ways = [(a, b, c), (a, c, b), (b, c, a)];
            let (frame, wiper) = ways.iter().find_map(|(a, b, c)| Some((Frame::between(a, b)?, *c)))?;
            (potentiometer(&frame, wiper, shapes)?, frame)
        }
        _ => return None,
    };
    let bodies = kind
        .bodies
        .map(|body| body.into_iter().map(|s| s.moved(|p| frame.placed(p))).collect());
    Some(Kind { bodies, ..kind })
}

/// Where the middle of a symbol is, and how far it is turned from one whose first pin is at the top.
struct Frame<'a> {
    pins: [&'a PinDef; 2],
    middle: Point,
    turn: f64,
    /// From the middle to where each pin ends.
    reach: [Nm; 2],
}

impl<'a> Frame<'a> {
    /// `None` unless the pins point at each other.
    fn between(top: &'a PinDef, foot: &'a PinDef) -> Option<Self> {
        let sum = top.at + foot.at;
        let mut frame = Self {
            pins: [top, foot],
            middle: Point::new(sum.x / 2, sum.y / 2),
            turn: top.angle - 270.0,
            reach: [0; 2],
        };
        let at = frame.upright(top.at);
        frame.reach = frame.pins.map(|pin| -at.y - pin.length);
        let faces = (foot.angle - top.angle).rem_euclid(360.0) == 180.0;
        (faces && at.x == 0 && at.y < 0 && frame.turn.rem_euclid(90.0) == 0.0).then_some(frame)
    }

    fn upright(&self, p: Point) -> Point {
        (p - self.middle).rotated(-self.turn)
    }

    fn placed(&self, p: Point) -> Point {
        p.rotated(self.turn) + self.middle
    }

    /// `None` if there is anything but straight lines.
    fn lines<'p>(&self, parts: impl IntoIterator<Item = &'p Part>) -> Option<Vec<(Point, Point)>> {
        let line = |part: &Part| match part.line {
            Line::Straight(a, b) => Some((self.upright(a), self.upright(b))),
            _ => None,
        };
        parts.into_iter().map(line).collect()
    }

    /// Whether both pins end this far from the middle, give or take `slack`.
    fn reaches(&self, high: f64, slack: f64) -> bool {
        self.reach.iter().all(|&reach| (to_mm(reach) - high).abs() <= slack)
    }

    /// Its pins as they are, but for the second one being `longer` in the American style.
    fn known_pins(&self, longer: f64) -> Vec<Pin> {
        let known = |pin: &PinDef, longer| Pin::new(pin.at, pin.angle, [pin.length, pin.length + mm(longer)]);
        vec![known(self.pins[0], 0.0), known(self.pins[1], longer)]
    }
}

/// How far two places may be apart, in millimetres.
const SLACK: f64 = TOLERANCE / 1e6;

/// Half the width and height of a drawing around the middle, in millimetres. `None` unless it is the same on all
/// sides.
fn sizes(lines: &[(Point, Point)]) -> Option<(f64, f64)> {
    let area = Rect::around(lines.iter().flat_map(|l| [l.0, l.1]));
    let near = |a: Nm, b: Nm| (a - b).abs() as f64 <= TOLERANCE;
    let is_even = !area.is_empty() && near(area.min.x, -area.max.x) && near(area.min.y, -area.max.y);
    is_even.then(|| (to_mm(area.max.x), to_mm(area.max.y)))
}

fn within(value: f64, [from, to]: [f64; 2]) -> bool {
    value >= from && value <= to
}

/// A box that both pins just reach.
fn resistor(letters: &'static str, frame: &Frame, lines: &[(Point, Point)]) -> Option<Kind> {
    let (wide, high) = sizes(lines)?;
    let ends = [-high, -0.9 * high, 0.9 * high, high];
    (within(high / wide, LONG) && frame.reaches(high, SLACK)).then(|| Kind {
        letters,
        pins: frame.known_pins(0.0),
        marks: Marks::NONE,
        bodies: [
            vec![upright(0.0, wide, (-high, high), false)],
            vec![zigzag(0.0, wide, 6, ends)],
        ],
    })
}

/// A resistor with a third pin, and between that and the box nothing but an arrow or a bar.
fn potentiometer(frame: &Frame, wiper: &PinDef, shapes: &[Vec<Part>]) -> Option<Kind> {
    let around = |shape: &Vec<Part>| Some(Rect::around(frame.lines(shape)?.into_iter().flat_map(|l| [l.0, l.1])));
    let is_box = |shape: &&Vec<Part>| around(shape).is_some_and(|area| area.contains(Point::ZERO));
    let (body, arrow): (Vec<_>, Vec<_>) = shapes.iter().partition(is_box);
    let lines = frame.lines(body.into_iter().flatten())?;
    let (wide, _) = sizes(&lines)?;
    let kind = resistor("RV", frame, &lines)?;

    let (from, to) = (
        frame.upright(wiper.at),
        frame.upright(wiper.at + Point::new(wiper.length, 0).rotated(wiper.angle)),
    );
    let is_level = from.y.abs() as f64 <= TOLERANCE && to.y == from.y && from.x.abs() > to.x.abs();
    let room = Rect::around([
        Point::new(mm(wide) * from.x.signum(), -mm(wide)),
        Point::new(to.x, mm(wide)),
    ])
    .grown(TOLERANCE as Nm);
    let marks = summary(arrow.iter().copied().flatten(), 0);
    let ends = frame.lines(arrow.into_iter().flatten())?;
    let is_arrow = (1..=ARROW).contains(&ends.len()) && ends.iter().all(|l| room.contains(l.0) && room.contains(l.1));
    let mut pins = kind.pins;
    pins.push(Pin::new(wiper.at, wiper.angle, [wiper.length; 2]));
    (is_level && is_arrow).then_some(Kind { pins, marks, ..kind })
}

/// Two plates, each a line or a filled box. Some have lines from the pins to the plates, which then grow in place of
/// the lower pin to reach the bent one.
fn capacitor(frame: &Frame, shapes: &[Vec<Part>], width: Nm) -> Option<Kind> {
    let lines = frame.lines(shapes.iter().flatten())?;
    let (wide, high) = sizes(&lines)?;
    let across = lines.iter().filter(|(a, b)| (a.x - b.x).abs() as f64 > TOLERANCE);
    let heights = || across.clone().map(|line| to_mm(line.0.y.abs()));
    let (inner, outer) = (heights().fold(f64::MAX, f64::min), heights().fold(0.0, f64::max));
    let is_filled = shapes.iter().flatten().all(|part| part.filled);
    let (plate, thick) = (inner.midpoint(outer), if is_filled { outer - inner } else { 0.0 });
    // A pin may end anywhere on a thick plate, or a hair before it.
    let is_reached = frame.reaches(if is_filled { plate } else { high }, thick.max(SLACK));
    if !within(plate / wide, APART) || !is_reached || thick > plate {
        return None;
    }
    let drawn = to_mm(width) + thick;
    let flat = |y| path(&[(-wide, y), (wide, y)]).wide(drawn);
    let bend = 0.75 * plate;
    let bent = bow(0.0, bend, bend + 0.3 * wide, wide).wide(drawn);
    let european = if is_filled {
        [-plate, plate]
            .map(|y| upright(0.0, wide, (y - thick / 2.0, y + thick / 2.0), true))
            .to_vec()
    } else {
        vec![flat(-plate), flat(plate)]
    };
    let mut bodies = [european, vec![flat(-plate), bent]];
    let has_leads = !is_filled && high - plate > SLACK;
    if has_leads {
        for (body, foot) in bodies.iter_mut().zip([plate, bend]) {
            body.extend([path(&[(0.0, -high), (0.0, -plate)]), path(&[(0.0, foot), (0.0, high)])]);
        }
    }
    let longer = if has_leads { 0.0 } else { to_mm(frame.reach[1]) - bend };
    Some(Kind {
        letters: "C",
        pins: frame.known_pins(longer),
        marks: Marks::NONE,
        bodies,
    })
}

/// The width its lines are drawn with.
fn usual_width(def: &SymbolDef) -> Nm {
    let shapes = def.units.iter().flat_map(|unit| &unit.shapes);
    shapes.map(|shape| shape.width).max().unwrap_or(0)
}
