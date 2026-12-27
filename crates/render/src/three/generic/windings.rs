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

/// A toroid: a core wound with wire, whose ends go to the pads. It lies on the board, or stands on its edge. One that
/// filters several lines has a winding for each, with a gap between them.
pub(super) fn toroid(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let stand = 0.2;
    if generic.form != Form::Upright {
        let ring = ring(generic, length / 2.0, height - stand);
        solid.join(ring.moved([0.0, 0.0, stand]));
        let (radius, wire) = (length / 2.0, wire(length / 2.0));
        for terminal in &generic.terminals {
            let [x, y] = terminal.at;
            let far = x.hypot(y).max(0.1);
            let pin = pin_radius(terminal);
            solid.cylinder(colour::TIN, terminal.at, [pin, pin], [-PIN_BELOW, stand + wire]);
            let on_ring = [x, y].map(|v| v / far * radius * 0.85);
            bar(solid, on_ring, terminal.at, wire, [stand, stand + wire]);
        }
        return;
    }
    // A mount has its pins beyond the core it carries.
    let beyond = if generic.name.contains("L_MOUNT") { 0.85 } else { 1.0 };
    let radius = height.min(length * beyond) / 2.0;
    let middle = height - radius;
    solid.tip(
        ring(generic, radius, width).moved([0.0, 0.0, -width / 2.0]),
        [0.0, middle],
    );
    if generic.name.contains("COMMONMODE") {
        // The plastic that holds the ring and its pins.
        solid.moulded(
            colour::BODY,
            [0.0, 0.0],
            [length, width],
            [stand, (height * 0.1).min(4.0)],
            0.3,
        );
    }
    for terminal in &generic.terminals {
        // Each end leaves the ring at its face and goes straight down.
        let [x, y] = terminal.at;
        let pin = pin_radius(terminal);
        let up = middle - (radius * radius - x * x).max(0.0).sqrt() * 0.85;
        solid.cylinder(colour::TIN, terminal.at, [pin, pin], [-PIN_BELOW, stand]);
        solid.cylinder(colour::COPPER, terminal.at, [pin, pin], [stand, up.max(stand + 0.5)]);
        let edge = y.clamp(-width / 2.0, width / 2.0);
        if (edge - y).abs() > pin {
            bar(
                solid,
                terminal.at,
                [x, edge],
                2.0 * pin,
                [up.max(stand + 0.5) - 2.0 * pin, up.max(stand + 0.5)],
            );
        }
    }
}

/// How thick the wire of a toroid is.
fn wire(radius: f64) -> f64 {
    (radius * 0.08).clamp(0.3, 0.8)
}

/// A wound core around the middle, from the board up to `high`.
fn ring(generic: &Generic, radius: f64, high: f64) -> Solid {
    let mut solid = Solid::default();
    let wire = wire(radius);
    let inner = radius * 0.5;
    solid.tube(colour::GREY, [inner, radius - wire], [wire, high - wire]);
    let windings = if generic.name.contains("COMMONMODE") {
        (generic.terminals.len() / 2).max(1)
    } else {
        1
    };
    let turns = 32 / windings;
    for turn in 0..turns * windings {
        if windings > 1 && turn % turns == 0 {
            continue;
        }
        let angle = TAU * turn as f64 / (turns * windings) as f64;
        let way = [angle.cos(), angle.sin()];
        let at = |r: f64| way.map(|v| v * r);
        bar(&mut solid, at(inner - wire), at(radius), wire, [0.0, high]);
    }
    solid
}

/// A coil of wire with nothing in it, along y, whose ends go out to its pads at both sides.
pub(super) fn air_coil(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let radius = height / 2.0;
    let (from, to) = (-width / 2.0, width / 2.0);
    // `4TURN`, or as many as fit.
    let words = generic.name.split(['_', ' ']);
    let said = words
        .filter_map(|w| w.strip_suffix("TURN")?.parse::<usize>().ok())
        .next();
    let turns = said.unwrap_or((width / (radius * 0.6)) as usize).max(1) + 1;
    let step = width / turns as f64;
    let wire = (step * 0.8).min(radius * 0.45);
    for i in 0..turns {
        let mut turn = Solid::default();
        turn.tube(colour::COPPER, [radius - wire, radius], [0.0, wire]);
        let at = from + (i as f64 + 0.5) * step - wire / 2.0;
        solid.lay(turn.moved([radius, 0.0, at]), true);
    }
    for t in &generic.terminals {
        let (side, y) = (t.at[0].signum(), t.at[1].clamp(from + wire / 2.0, to - wire / 2.0));
        let (inner, outer) = (t.at[0] - side * t.half[0], side * length / 2.0);
        let mut piece = |colour, a: f64, b: f64| {
            solid.cuboid(
                colour,
                [a.min(b), y - wire / 2.0, 0.0],
                [a.max(b), y + wire / 2.0, wire],
            );
        };
        piece(colour::COPPER, 0.0, inner);
        piece(colour::TIN, inner, outer);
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
