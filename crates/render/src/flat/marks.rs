//! Things in progress, drawn over everything else.

use ecad_model::*;

use super::{
    palette::Palette,
    prims::{Class, Ink, Prim},
};
use crate::geometry::{self, Solid};

/// Something in progress, drawn over everything. Sizes on screen do not change with the zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// A measuring line, with a dot at each end.
    Measure(Point, Point),
    Line(Point, Point, Tone),
    Dot(Point, Tone),
    Ring(Point, Nm, Tone),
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
}

/// Adds all marks, as large on screen whatever the zoom.
pub(crate) fn draw(all: &[Mark], ratio: f32, origin: Point, out: &mut Vec<Ink>) {
    let tone = |t: Tone| match t {
        Tone::Ink => Palette::Ink,
        Tone::Gold => Palette::Gold,
        Tone::Error => Palette::Error,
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
            Mark::Dot(p, t) => line(p, p, origin, tone(t), 7.0 * ratio, 0.0, out),
            Mark::Ring(p, r, t) => out.extend(disc(p, r as f64).map(|prim| Ink {
                prim,
                colour: tone(t) as u32,
                line: 1.5 * ratio,
                ..Default::default()
            })),
            Mark::Box { area, touching } => selection(area, touching, ratio, origin, out),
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
