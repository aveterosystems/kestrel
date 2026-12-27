//! Pins from the pads they stand on: each becomes a shape of the description, where its pad is.

use ecad_model::mm;

use super::feet::Foot;
use super::{Axis, Figure, Form, PinKind, Pins, Shape};

/// How far a bent pin starts inside the body, in millimetres, so that it's joined to it.
const INSIDE: f64 = 0.3;
/// Steps of a bend.
const STEPS: usize = 4;

/// The room the solids take, seen from above with y down.
pub(super) type Plan = [[f64; 2]; 2];

/// A pin, and the part of it that lies on its pad.
pub(super) struct Pin {
    pub shape: Shape,
    pub foot: Option<Plan>,
}

/// The pin on one pad.
pub(super) fn pin(pins: &Pins, foot: &Foot, body: Plan) -> Result<Pin, String> {
    match pins.kind {
        PinKind::Straight => straight(pins, foot),
        PinKind::Flat => flat(pins, foot, body),
        PinKind::Gull | PinKind::J => bent(pins, foot, body),
        PinKind::Without => Err("there is none.".into()),
    }
}

/// The pads that pins are for, where `1-8` is short for all from 1 to 8. The error names one that isn't there.
pub(super) fn named(pins: &Pins, feet: &[Foot]) -> Result<Vec<String>, String> {
    let is_pad = |number: &str| feet.iter().any(|foot| foot.number == number);
    let mut all = vec![];
    for word in &pins.pads {
        let ends: Option<(u16, u16)> = word
            .split_once('-')
            .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
        match ends {
            Some((from, upto)) if !is_pad(word) && from <= upto => {
                all.extend((from..=upto).map(|number| number.to_string()));
            }
            _ => all.push(word.clone()),
        }
    }
    match all.iter().find(|number| !is_pad(number)) {
        Some(number) => Err(format!("the footprint has no pad {number}.")),
        None => Ok(all),
    }
}

fn straight(pins: &Pins, foot: &Foot) -> Result<Pin, String> {
    let (form, [x, y]) = match pins.size[..] {
        [round] => (Form::Cylinder, [round, round]),
        [x, y] => (Form::Box, [x, y]),
        _ => return Err("a straight pin has a size across x and y, or one for a round pin.".into()),
    };
    let Some(hole) = foot.hole else {
        return Err(format!(
            "pad {} has no hole for a straight pin. Make it gull, j or flat.",
            foot.number
        ));
    };
    if pins.below.is <= 0 || pins.up.is < 0 {
        return Err("a straight pin needs “below”, how far it goes below the top of the board.".into());
    }
    if !hole.takes([x.mm(), y.mm()], form == Form::Cylinder) {
        let of = |[a, b]: [f64; 2]| {
            if a == b {
                format!("{a} mm")
            } else {
                format!("{a} × {b} mm")
            }
        };
        return Err(format!(
            "a pin of {} doesn't fit the hole of {} in pad {}.",
            of([x.mm(), y.mm()]),
            of(hole.size),
            foot.number
        ));
    }
    let place = |v: f64| Figure::new(mm(v), pins.from);
    let shape = Shape {
        form,
        at: [
            place(hole.at[0]),
            place(hole.at[1]),
            Figure::new(-pins.below.is, pins.below.from),
        ],
        size: [x, y, Figure::new(pins.below.is + pins.up.is, pins.below.from)],
        ..Default::default()
    };
    Ok(Pin { shape, foot: None })
}

/// The side of the body that a pad is at: the axis, and whether it is up or down that axis.
fn side(foot: &Foot, [min, max]: Plan) -> (usize, f64) {
    let beyond = |i: usize| (foot.at[i] - (min[i] + max[i]) / 2.0).abs() + foot.half[i] - (max[i] - min[i]) / 2.0;
    let axis = if beyond(0) >= beyond(1) { 0 } else { 1 };
    (
        axis,
        if foot.at[axis] >= (min[axis] + max[axis]) / 2.0 {
            1.0
        } else {
            -1.0
        },
    )
}

/// From the tips of one side to those of the other, if it is given for that axis.
fn span(pins: &Pins, axis: usize) -> Option<f64> {
    pins.span.get(axis).or(pins.span.first()).map(|span| span.mm())
}

fn flat(pins: &Pins, foot: &Foot, body: Plan) -> Result<Pin, String> {
    let [width, length, thick] = pins.size[..] else {
        return Err("a flat pin has a width, a length and a thickness.".into());
    };
    let (axis, way) = side(foot, body);
    let middle = |i: usize| (body[0][i] + body[1][i]) / 2.0;
    let is_middle = (0..2).all(|i| (foot.at[i] - middle(i)).abs() < (body[1][i] - body[0][i]) / 10.0);
    let mut at = foot.at;
    let mut size = [width, length];
    if !is_middle {
        size = if axis == 0 { [length, width] } else { [width, length] };
        if let Some(span) = span(pins, axis) {
            at[axis] = middle(axis) + way * (span - length.mm()) / 2.0;
        }
    }
    let half = size.map(|size| size.mm() / 2.0);
    let place = |v: f64| Figure::new(mm(v), pins.from);
    let shape = Shape {
        at: [place(at[0]), place(at[1]), place(0.0)],
        size: [size[0], size[1], thick],
        ..Default::default()
    };
    Ok(Pin {
        shape,
        foot: Some(around(at, half)),
    })
}

/// A gull wing or a J, as an outline from the side that is as long as the pin is wide.
fn bent(pins: &Pins, foot: &Foot, body: Plan) -> Result<Pin, String> {
    let is_gull = pins.kind == PinKind::Gull;
    let [width, thick] = pins.size[..] else {
        return Err("a bent pin has a width and a thickness.".into());
    };
    let (axis, way) = side(foot, body);
    let span = span(pins, axis).ok_or("a bent pin needs “span”, from the tips on one side to those on the other.")?;
    let (middle, reach) = (
        (body[0][axis] + body[1][axis]) / 2.0,
        (body[1][axis] - body[0][axis]) / 2.0,
    );
    let (tip, length, thick, out) = (span / 2.0, pins.foot.mm(), thick.mm(), pins.out.mm());
    if length <= 0.0 || out <= 0.0 || thick <= 0.0 {
        return Err("a bent pin needs “foot”, “out” and a thickness above 0.".into());
    }
    let heel = tip - length;
    let least = if is_gull { reach } else { reach + thick };
    if (if is_gull { heel } else { tip }) < least {
        return Err(format!(
            "at pad {} the tips are {span} mm apart with a foot of {length} mm, which leaves no room beside a body {:.2} mm wide.",
            foot.number,
            reach * 2.0
        ));
    }
    let (low, high, start) = (thick / 2.0, out + thick / 2.0, reach - INSIDE);
    let line = if is_gull {
        let knee = reach + (heel - reach) * 0.4;
        vec![[start, high], [knee, high], [heel, low], [tip, low]]
    } else {
        let edge = tip - thick / 2.0;
        vec![[start, high], [edge, high], [edge, low], [heel, low]]
    };
    let place = |v: f64| Figure::new(mm(v), pins.from);
    let points = thickened(&bent_round(&line, thick), thick);
    let points = points
        .into_iter()
        .map(|[out, z]| [place(way * out + middle - foot.at[axis]), place(z)]);
    let mut size = [Figure::default(); 3];
    size[1 - axis] = width;
    let shape = Shape {
        form: Form::Outline(points.collect()),
        along: if axis == 0 { Axis::Y } else { Axis::X },
        at: [place(foot.at[0]), place(foot.at[1]), place(0.0)],
        size,
        ..Default::default()
    };
    let mut at = foot.at;
    at[axis] = middle + way * (heel + tip) / 2.0;
    let mut half = [width.mm() / 2.0; 2];
    half[axis] = length / 2.0;
    Ok(Pin {
        shape,
        foot: Some(around(at, half)),
    })
}

fn around(at: [f64; 2], half: [f64; 2]) -> Plan {
    [[at[0] - half[0], at[1] - half[1]], [at[0] + half[0], at[1] + half[1]]]
}

/// A line with its corners rounded, as sheet metal bends.
fn bent_round(line: &[[f64; 2]], radius: f64) -> Vec<[f64; 2]> {
    let mix = |a: [f64; 2], b: [f64; 2], part: f64| [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part];
    let long = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let mut all = vec![line[0]];
    for corner in line.windows(3) {
        let [before, at, after] = [corner[0], corner[1], corner[2]];
        let (a, b) = (long(at, before), long(at, after));
        let cut = radius.min(a * 0.45).min(b * 0.45);
        let (from, upto) = (mix(at, before, cut / a), mix(at, after, cut / b));
        all.extend((0..=STEPS).map(|i| {
            let part = i as f64 / STEPS as f64;
            mix(mix(from, at, part), mix(at, upto, part), part)
        }));
    }
    all.extend(line.last());
    all
}

/// The outline of a line that is `thick`.
fn thickened(line: &[[f64; 2]], thick: f64) -> Vec<[f64; 2]> {
    let way = |a: [f64; 2], b: [f64; 2]| {
        let long = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-12);
        [(b[0] - a[0]) / long, (b[1] - a[1]) / long]
    };
    let side = |by: f64| {
        (0..line.len()).map(move |i| {
            let after = way(line[i.min(line.len() - 2)], line[i.min(line.len() - 2) + 1]);
            let before = way(line[i.max(1) - 1], line[i.max(1)]);
            let scale = by / (1.0 + before[0] * after[0] + before[1] * after[1]);
            [
                line[i][0] - (before[1] + after[1]) * scale,
                line[i][1] + (before[0] + after[0]) * scale,
            ]
        })
    };
    let mut all: Vec<[f64; 2]> = side(thick / 2.0).collect();
    let mut other: Vec<[f64; 2]> = side(-thick / 2.0).collect();
    other.reverse();
    all.extend(other);
    all
}
