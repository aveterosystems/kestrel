//! Pins of symbols, with their marks, names and numbers.
//!
//! Ported from the Plot functions in KiCad's eeschema/sch_pin.cpp.
//! Copyright (C) Jean-Pierre Charras, jp.charras at wanadoo.fr
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::*;

use super::words::plain;
use crate::{
    geometry::Solid,
    schematic::painter::{LETTER, LINE, Level, MIL, PEN, Painter, Shade},
    text,
};

/// The space between a pin and its number or name, as in KiCad's window. Its drawings leave 4 mils less before 10.0.9.
const PIN_GAP: Nm = 8 * MIL + PEN;

/// The usual radius of the marks on a pin.
const PIN_MARK: Nm = 25 * MIL;

/// Where a wire joins a pin, and where the pin meets the body.
pub fn pin_ends(s: &Symbol, pin: &PinDef) -> (Point, Point) {
    let to = pin.at + Point::new(pin.length, 0).rotated(pin.angle);
    (s.apply(pin.at), s.apply(to))
}

/// One step along a pin towards the body. A pin without a length still has a direction in the file, but no use for it.
fn towards(from: Point, to: Point) -> Point {
    let d = to - from;
    if d.x == 0 && d.y != 0 {
        Point::new(0, d.y.signum())
    } else {
        Point::new(if d.x < 0 { -1 } else { 1 }, 0)
    }
}

/// The line of a pin and the marks that say what kind it is.
pub fn pin_lines(p: &mut Painter, pin: &PinDef, at: Point, end: Point, faded: u32) {
    let colour = Shade::Line as u32 | faded;
    let spot = Spot {
        end,
        out: towards(end, at),
    };
    if matches!(pin.shape, PinShape::Inverted | PinShape::InvertedClock) {
        let middle = spot.place(1, 0);
        let off = Point::new(PIN_MARK, 0);
        let ring = Arc3 {
            start: middle + off,
            mid: middle - off,
            end: middle + off,
        };
        p.add(Level::Line, LINE, colour, 0, &Solid::arc(&ring, PEN as f64 / 2.0));
    }
    let start = match pin.shape {
        PinShape::Inverted | PinShape::InvertedClock | PinShape::EdgeClockHigh => 2,
        _ => 0,
    };
    p.strokes(LINE, colour, PEN, &[spot.place(start, 0), at]);
    for line in spot.marks(pin.shape) {
        p.strokes(LINE, colour, PEN, &line);
    }
    if pin.kind == PinKind::NoConnect {
        for y in [15 * MIL, -15 * MIL] {
            let d = Point::new(15 * MIL, y);
            p.strokes(LINE, colour, PEN, &[at - d, at + d]);
        }
    }
}

/// Where a pin meets the body of its symbol, and which way it leads out.
struct Spot {
    end: Point,
    out: Point,
}

impl Spot {
    /// A place `along` the pin from the body, and `across` to its right or below it, in sizes of a mark.
    fn place(&self, along: Nm, across: Nm) -> Point {
        let (end, out) = (self.end, self.out);
        let side = if out.y == 0 { Point::new(0, 1) } else { Point::new(1, 0) };
        let (along, across) = (along * PIN_MARK, across * PIN_MARK);
        end + Point::new(out.x * along + side.x * across, out.y * along + side.y * across)
    }

    /// The lines that show the shape of a pin.
    fn marks(&self, shape: PinShape) -> Vec<Vec<Point>> {
        let line = |places: &[(Nm, Nm)]| places.iter().map(|&(a, b)| self.place(a, b)).collect();
        let clock = line(&[(0, 1), (-2, 0), (0, -1)]);
        let low = line(&[(2, 0), (2, -2), (0, 0)]);
        match shape {
            PinShape::EdgeClockHigh => vec![line(&[(0, 1), (2, 0), (0, -1)])],
            PinShape::Clock | PinShape::InvertedClock => vec![clock],
            PinShape::ClockLow => vec![clock, low],
            PinShape::InputLow => vec![low],
            PinShape::OutputLow => vec![line(&[(0, -2), (2, 0)])],
            PinShape::NonLogic => vec![line(&[(-1, -1), (1, 1)]), line(&[(-1, 1), (1, -1)])],
            _ => vec![],
        }
    }
}

/// The name and number of a pin.
pub fn pin_words(p: &mut Painter, def: &SymbolDef, pin: &PinDef, at: Point, end: Point, faded: u32) {
    let (ink, quiet) = (Shade::Ink as u32 | faded, Shade::Quiet as u32 | faded);
    let shown = |on: bool, text: &str, size: Nm| on && !text.is_empty() && text != "~" && size > 0;
    let name = shown(def.show_pin_names, &pin.name, pin.name_size);
    let number = shown(def.show_pin_numbers, &pin.number, pin.number_size);
    let way = towards(at, end);
    let (upright, angle) = (way.x == 0, if way.x == 0 { 90.0 } else { 0.0 });
    let mid = Point::new(at.x.midpoint(end.x), at.y.midpoint(end.y));
    // Above a level pin is to the left of one that stands.
    let above = |by: Nm| {
        if upright {
            mid - Point::new(by, 0)
        } else {
            mid - Point::new(0, by)
        }
    };
    let words = ecad_nets::unescape(&pin.name);
    let inside = def.pin_name_offset;
    if name && inside > 0 {
        let h = if way.x > 0 || way.y < 0 {
            HAlign::Left
        } else {
            HAlign::Right
        };
        let place = end + Point::new(way.x * inside, way.y * inside);
        p.words(ink, &words, place, angle, &plain(pin.name_size, h, VAlign::Middle));
    } else if name {
        let style = plain(pin.name_size, HAlign::Centre, VAlign::Bottom);
        p.words(ink, &words, above(PIN_GAP), angle, &style);
    }
    if number {
        let below = name && inside == 0;
        let (place, v) = if below {
            (above(-PIN_GAP), VAlign::Top)
        } else {
            (above(PIN_GAP), VAlign::Bottom)
        };
        pin_number(p, quiet, pin, place, angle, v);
    }
}

/// A pin's number, or several one above the other in brackets when they share the pin and are too many for a line.
fn pin_number(p: &mut Painter, colour: u32, pin: &PinDef, at: Point, angle: f64, v: VAlign) {
    let size = pin.number_size;
    let style = plain(size, HAlign::Centre, v);
    let long = |s: &str| text::width(s, &style) as Nm + 3 * (size / 8);
    let inner = pin.number.strip_prefix('[').and_then(|n| n.strip_suffix(']'));
    let list = inner.filter(|n| n.contains(',') && long(&pin.number) > pin.length.max(50 * MIL));
    let Some(list) = list else {
        p.words(colour, &pin.number, at, angle, &style);
        return;
    };
    let lines: Vec<&str> = list.split(',').map(str::trim).collect();
    let (pitch, n) = (size * 13 / 10, lines.len() as Nm);
    let first = match v {
        VAlign::Bottom => -(2 * n - 1) * pitch / 2,
        VAlign::Top => pitch / 2,
        VAlign::Middle => -(n - 1) * pitch / 2,
    };
    // Along the text, and down from one line to the next.
    let place = |x: Nm, y: Nm| Point::new(x, y).rotated(angle) + at;
    for (i, l) in lines.iter().enumerate() {
        let middle = plain(size, HAlign::Centre, VAlign::Middle);
        p.words(colour, l, place(0, first + i as Nm * pitch), angle, &middle);
    }
    let wide = lines.iter().map(|l| long(l)).max().unwrap_or(0) / 2 + size / 3;
    let (top, bottom) = (first - 2 * (size / 3), first + (n - 1) * pitch);
    for side in [-1, 1] {
        let x = |by: Nm| side * (wide + by);
        let mid = top.midpoint(bottom);
        let brace = [
            (0, top),
            (size / 6, top),
            (size / 3, mid),
            (size / 6, bottom),
            (0, bottom),
        ];
        let points = brace.map(|(by, y)| place(x(by), y));
        let r = PEN as f64 / 2.0;
        let lines: Vec<_> = points.windows(2).map(|w| Solid::Line { a: w[0], b: w[1], r }).collect();
        p.add(Level::Letters, LETTER, colour, size, &lines);
    }
}
