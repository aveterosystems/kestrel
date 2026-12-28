//! Things in progress, drawn over everything else.

use std::sync::Arc;

use ecad_model::*;

use super::{
    palette::Palette,
    prims::{Class, Ink, Prim},
};
use crate::{
    camera::Camera,
    geometry::{self, Solid},
};

/// Something in progress, drawn over everything. Sizes on screen do not change with the zoom.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// A measuring line, with a dot at each end.
    Measure(Point, Point),
    Line(Point, Point, Tone),
    Dot(Point, Tone),
    Ring(Point, Nm, Tone),
    /// A place to go to: a ring with ground on both sides, and a dashed line to it from where that starts.
    Target(Point, Option<Point>),
    /// Where something is measured from: a cross in a ring.
    Origin(Point),
    /// The place of what is wrong and looked at.
    Spot(Point),
    /// A distance that matters, from edge to edge. One that is wrong glows.
    Gap(Point, Point, Tone),
    /// A few words beside a place.
    Words(Point, Arc<str>),
    /// The box that selects. Dashed means it takes whatever it touches.
    Box {
        area: Rect,
        touching: bool,
    },
}

/// What a mark is for, which gives its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ink,
    Gold,
    Error,
    /// Of what was added since an earlier version, and of what changed.
    Added,
    Changed,
}

/// Adds all marks, as large on screen whatever the zoom.
pub(crate) fn draw(all: &[Mark], camera: &Camera, ratio: f32, origin: Point, out: &mut Vec<Ink>) {
    let tone = |t: Tone| match t {
        Tone::Ink => Palette::Ink,
        Tone::Gold => Palette::Gold,
        Tone::Error => Palette::Error,
        Tone::Added => Palette::Added,
        Tone::Changed => Palette::Changed,
    };
    let disc = |at: Point, r: f64| Prim::new(&Solid::disc(at, r), Class::Graphic, 0, origin);
    for m in all {
        match *m {
            Mark::Line(a, b, t) => line(a, b, origin, tone(t), 1.5 * ratio, 0.0, out),
            Mark::Measure(a, b) => {
                line(a, b, origin, Palette::Gold, 1.5 * ratio, 0.0, out);
                for p in [a, b] {
                    line(p, p, origin, Palette::Gold, 6.0 * ratio, 0.0, out);
                }
            }
            // Ground round dots and rings, so they still show on a filled shape of their own colour.
            Mark::Dot(p, t) => {
                line(p, p, origin, Palette::Ground, 10.0 * ratio, 0.0, out);
                line(p, p, origin, tone(t), 7.0 * ratio, 0.0, out);
            }
            Mark::Ring(p, r, t) => {
                for (colour, wide) in [(Palette::Ground, 4.5), (tone(t), 1.5)] {
                    out.extend(disc(p, r as f64).map(|prim| Ink {
                        prim,
                        colour: colour as u32,
                        line: wide * ratio,
                        ..Default::default()
                    }));
                }
            }
            Mark::Gap(a, b, t) => gap([a, b], tone(t), ratio, origin, out),
            Mark::Target(at, from) => target(at, from, ratio, origin, out),
            Mark::Origin(at) => cross(at, camera, ratio, origin, out),
            Mark::Spot(at) => spot(at, ratio, origin, out),
            Mark::Words(at, ref words) => write(words, at, camera, ratio, origin, out),
            Mark::Box { area, touching } => selection(area, touching, ratio, origin, out),
        }
    }
}

/// A line with a dot at each end, with ground round it and for an error a glow round its middle.
fn gap([a, b]: [Point; 2], colour: Palette, ratio: f32, origin: Point, out: &mut Vec<Ink>) {
    let middle = a + Point::new((b.x - a.x) / 2, (b.y - a.y) / 2);
    if matches!(colour, Palette::Error) {
        line(middle, middle, origin, Palette::FlagGlow, 36.0 * ratio, 0.0, out);
    }
    for (colour, wide, dot) in [(Palette::Ground, 5.0, 8.0), (colour, 2.0, 5.0)] {
        line(a, b, origin, colour, wide * ratio, 0.0, out);
        for end in [a, b] {
            line(end, end, origin, colour, dot * ratio, 0.0, out);
        }
    }
}

/// A ring round a place, and a dashed line to it.
fn target(at: Point, from: Option<Point>, ratio: f32, origin: Point, out: &mut Vec<Ink>) {
    if let Some(from) = from {
        line(from, at, origin, Palette::Ground, 3.5 * ratio, 0.0, out);
        line(from, at, origin, Palette::Ink, 1.2 * ratio, 4.5 * ratio, out);
    }
    for (colour, ring) in [(Palette::Ground, 4.5), (Palette::Ink, 1.8)] {
        line(at, at, origin, colour, 15.0 * ratio, 0.0, out);
        if let Some(last) = out.last_mut() {
            last.line = ring * ratio;
        }
    }
}

/// A cross in a ring, with ground round both.
fn cross(at: Point, camera: &Camera, ratio: f32, origin: Point, out: &mut Vec<Ink>) {
    let arm = (9.0 * f64::from(ratio) / camera.scale).round() as Nm;
    for (colour, wide) in [(Palette::Ground, 4.5), (Palette::Ink, 1.5)] {
        for by in [Point::new(arm, 0), Point::new(0, arm)] {
            line(at - by, at + by, origin, colour, wide * ratio, 0.0, out);
        }
        line(at, at, origin, colour, (11.0 + wide) * ratio, 0.0, out);
        if let Some(last) = out.last_mut() {
            last.line = wide * ratio;
        }
    }
}

/// A ring round a dot, with ground round the ring and a glow round it all.
fn spot(at: Point, ratio: f32, origin: Point, out: &mut Vec<Ink>) {
    // The colour, pixels from the middle, and pixels of line or none for a disc.
    let rings = [
        (Palette::FlagGlow, 9.0, 0.0),
        (Palette::Ground, 5.0, 3.4),
        (Palette::Ink, 5.0, 1.7),
        (Palette::Ink, 2.2, 0.0),
    ];
    for (colour, radius, ring) in rings {
        line(at, at, origin, colour, 2.0 * radius * ratio, 0.0, out);
        if let Some(last) = out.last_mut() {
            last.line = ring * ratio;
        }
    }
}

/// Words to the right of a place and above it, in strokes as every letter in a drawing.
fn write(words: &str, at: Point, camera: &Camera, ratio: f32, origin: Point, out: &mut Vec<Ink>) {
    const HIGH: f64 = 12.0;
    let nanometres = f64::from(ratio) / camera.scale;
    let flip = if camera.flipped { -1.0 } else { 1.0 };
    let place = |[x, y]: [f64; 2]| {
        let by = [(13.0 + x * HIGH) * flip, y * HIGH - 9.0].map(|pixels| (pixels * nanometres).round() as Nm);
        at + Point::new(by[0], by[1])
    };
    let (mut strokes, mut along) = (vec![], 0.0);
    for letter in words.chars() {
        let glyph = ecad_text::glyph(letter);
        let lines = ecad_text::segments(&glyph.strokes);
        strokes.extend(lines.map(|(a, b)| [a, b].map(|p| place([p[0] + along, p[1]]))));
        along += glyph.width;
    }
    for (colour, width) in [(Palette::Ground, 5.0), (Palette::Ink, 1.5)] {
        for &[a, b] in &strokes {
            line(a, b, origin, colour, width * ratio, 0.0, out);
        }
    }
}

/// The box that selects.
fn selection(area: Rect, touching: bool, ratio: f32, origin: Point, out: &mut Vec<Ink>) {
    let fill = Prim::new(&Solid::upright(&area), Class::Graphic, 0, origin);
    out.extend(fill.map(|prim| Ink {
        prim,
        colour: Palette::ActionFaint as u32,
        ..Default::default()
    }));
    let dash = if touching { 4.5 * ratio } else { 0.0 };
    geometry::edges(&geometry::corners(&area))
        .for_each(|(a, b)| line(a, b, origin, Palette::Action, 1.2 * ratio, dash, out));
}

/// A line as wide on screen whatever the zoom.
pub(crate) fn line(a: Point, b: Point, origin: Point, colour: Palette, width: f32, dash: f32, out: &mut Vec<Ink>) {
    let solid = Solid::Line { a, b, r: 0.0 };
    out.extend(Prim::new(&solid, Class::Graphic, 0, origin).map(|prim| Ink {
        prim,
        colour: colour as u32,
        grow: width / 2.0,
        dash,
        ..Default::default()
    }));
}
