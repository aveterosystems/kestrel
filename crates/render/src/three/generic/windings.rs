//! Parts that show their windings: transformers with a ferrite core around a bobbin, and toroids lying flat.

use std::f64::consts::TAU;

use super::{
    Form, Generic,
    cases::{legs, pin_radius},
    solid::{Solid, colour},
    through_hole::PIN_BELOW,
};

/// A transformer on a bobbin with a pair of E cores.
pub(super) fn transformer(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let stand = 0.3;
    legs(generic, solid, [length, width], stand);
    if generic.form == Form::Upright {
        return upright(solid, [length, width, height], stand);
    }
    // The winding runs from one row of pins to the other.
    let across = distinct(generic, 1) < distinct(generic, 0);
    let (along, wide) = if across { (width, length) } else { (length, width) };
    let mut part = |colour, [a0, a1]: [f64; 2], b: f64, [z0, z1]: [f64; 2], bevel: f64| {
        let (centre, size) = ([(a0 + a1) / 2.0, 0.0], [a1 - a0, 2.0 * b]);
        let turn = |[a, b]: [f64; 2]| if across { [b, a] } else { [a, b] };
        solid.moulded(colour, turn(centre), turn(size), [z0 * height, z1 * height], bevel);
    };
    let [end, half] = [along / 2.0, wide / 2.0];
    let yoke = along * 0.14;
    let leg = wide * 0.14;
    let low = stand / height;
    for side in [-1.0, 1.0] {
        let span = |from: f64, to: f64| [(side * from).min(side * to), (side * from).max(side * to)];
        // The rail that holds the pins, the core's yoke on it, and the flange of the bobbin behind that.
        part(colour::BODY, span(end - yoke * 1.7, end), half, [low, 0.24], 0.1);
        part(colour::GREY, span(end - yoke, end - 0.1), half - 0.1, [0.24, 0.76], 0.2);
        part(
            colour::BODY,
            span(end - yoke * 1.5, end - yoke),
            half - leg,
            [0.2, 1.0],
            0.1,
        );
    }
    let inner = end - yoke * 1.5;
    part(colour::TAPE, [-inner, inner], half - leg - 0.4, [0.12, 0.95], 0.8);
    for side in [-1.0, 1.0] {
        let y = side * (half - 0.1 - leg / 2.0);
        let (centre, size) = ([0.0, y], [2.0 * (end - yoke), leg]);
        let turn = |[a, b]: [f64; 2]| if across { [b, a] } else { [a, b] };
        let z = [0.24 * height, 0.76 * height];
        solid.moulded(colour::GREY, turn(centre), turn(size), z, 0.0);
    }
}

/// The same with its winding upright, and the core standing around it.
fn upright(solid: &mut Solid, [length, width, height]: [f64; 3], stand: f64) {
    let base = height * 0.12;
    let yoke = height * 0.14;
    let deep = width * 0.42;
    let leg = length * 0.13;
    solid.moulded(colour::BODY, [0.0, 0.0], [length, width], [stand, base], 0.2);
    let core = [length * 0.92, deep];
    solid.moulded(colour::GREY, [0.0, 0.0], core, [base, base + yoke], 0.2);
    solid.moulded(colour::GREY, [0.0, 0.0], core, [height - yoke, height], 0.2);
    for side in [-1.0, 1.0] {
        let centre = [side * (core[0] - leg) / 2.0, 0.0];
        solid.moulded(colour::GREY, centre, [leg, deep], [base + yoke, height - yoke], 0.0);
    }
    let size = [core[0] - 2.0 * leg - 0.6, width * 0.86];
    solid.moulded(
        colour::TAPE,
        [0.0, 0.0],
        size,
        [base + yoke * 0.6, height - yoke * 1.1],
        1.0,
    );
}

/// A toroid lying on the board: a core wound with wire, whose ends go to the pads.
pub(super) fn toroid(generic: &Generic, solid: &mut Solid) {
    let [length, _, height] = generic.mm();
    let radius = length / 2.0;
    let wire = (radius * 0.08).clamp(0.3, 0.8);
    let inner = radius * 0.5;
    let stand = 0.2;
    solid.tube(colour::GREY, [inner, radius - wire], [stand + wire, height - wire]);
    let turns = 26;
    for turn in 0..turns {
        let angle = TAU * f64::from(turn) / f64::from(turns);
        let way = [angle.cos(), angle.sin()];
        let at = |r: f64| way.map(|v| v * r);
        bar(solid, at(inner - wire), at(radius), wire, [stand, height]);
    }
    for terminal in &generic.terminals {
        let [x, y] = terminal.at;
        let far = x.hypot(y).max(0.1);
        let pin = pin_radius(terminal);
        solid.cylinder(colour::TIN, terminal.at, [pin, pin], [-PIN_BELOW, stand + wire]);
        let on_ring = [x, y].map(|v| v / far * radius * 0.85);
        bar(solid, on_ring, terminal.at, wire, [stand, stand + wire]);
    }
}

/// A straight piece of wire from one point to another, seen from above.
fn bar(solid: &mut Solid, from: [f64; 2], to: [f64; 2], wide: f64, [low, high]: [f64; 2]) {
    let [x, y] = [to[0] - from[0], to[1] - from[1]];
    let long = x.hypot(y);
    if long < 1e-6 {
        return;
    }
    let [a, b] = [-y / long * wide / 2.0, x / long * wide / 2.0];
    let ring = vec![
        [from[0] - a, from[1] - b],
        [to[0] - a, to[1] - b],
        [to[0] + a, to[1] + b],
        [from[0] + a, from[1] + b],
    ];
    solid.loft(colour::COPPER, &[(low, ring.clone()), (high, ring)], false);
}

/// How many different places the pads have along an axis.
fn distinct(generic: &Generic, axis: usize) -> usize {
    let places = generic.terminals.iter().map(|t| (t.at[axis] * 10.0).round() as i64);
    places.collect::<std::collections::BTreeSet<_>>().len()
}
