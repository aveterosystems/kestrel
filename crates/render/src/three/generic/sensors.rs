//! Sensors with an opening to what they measure, current transducers, and antennas.

use super::{
    Form, Generic,
    cases::{block, legs},
    drawing::around,
    solid::{Solid, colour},
};

/// The steel mesh over a gas sensor.
const MESH: ecad_step::Colour = [0.5, 0.52, 0.54, 1.0];

/// A sensor. The drawing shows its ports: circles for those on top, and narrow steps for those at its front.
pub(super) fn sensor(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let size = [length, width];
    if generic.form == Form::Round {
        return can(generic, solid);
    }
    legs(generic, solid, size, 0.1);
    let steps = &generic.drawing.steps;
    let widest = steps.iter().map(|s| s.wide()).fold(0.0, f64::max);
    let spouts = || steps.iter().filter(|s| s.wide() < widest * 0.7);
    let small = length.min(width);
    let ports: Vec<([f64; 2], f64)> = {
        let circles = || {
            generic
                .drawing
                .circles
                .iter()
                .filter(|(_, r)| *r > small * 0.05)
                .copied()
        };
        // The larger of two circles in one place is the port, and the smaller its bore.
        let outer =
            circles().filter(|(at, r)| !circles().any(|(o, or)| or > *r && (o[0] - at[0]).hypot(o[1] - at[1]) < or));
        outer.collect()
    };
    let body = if ports.is_empty() { height } else { height * 0.55 };
    if spouts().next().is_some() && generic.family.has_nose() {
        let [min, max] = [
            [-length / 2.0, spouts().map(|s| s.y[1]).fold(-width / 2.0, f64::max)],
            [length / 2.0, width / 2.0],
        ];
        solid.cuboid(generic.housing, [min[0], min[1], 0.1], [max[0], max[1], height]);
        spout(generic, solid, min[1]);
        return;
    }
    solid.moulded(generic.housing, [0.0, 0.0], size, [0.1, body], (small * 0.04).min(0.3));
    for (at, radius) in &ports {
        solid.cylinder(generic.housing, *at, [*radius; 2], [body, height]);
        solid.cylinder(colour::HOLE, *at, [radius * 0.45; 2], [height, height + 0.02]);
    }
    if ports.is_empty() {
        solid.cylinder(colour::HOLE, [0.0, 0.0], [small * 0.12; 2], [body, body + 0.02]);
    }
    generic.mark(solid, size, body, small * 0.05);
}

/// The tubes at the front of a pressure sensor, one or two beside each other, from the front to `edge`.
fn spout(generic: &Generic, solid: &mut Solid, edge: f64) {
    let [length, width, height] = generic.mm();
    let front = -width / 2.0;
    let loops = generic.drawing.loops.iter().map(|l| around(l));
    let tubes: Vec<[f64; 2]> = loops
        .filter(|[min, max]| max[0] - min[0] < length * 0.4 && min[1] < edge - 0.5)
        .map(|[min, max]| [(min[0] + max[0]) / 2.0, (max[0] - min[0]) / 2.0])
        .collect();
    let mut tubes = if tubes.is_empty() {
        vec![[0.0, height * 0.2]]
    } else {
        tubes
    };
    tubes.sort_by(|a, b| a[0].total_cmp(&b[0]));
    tubes.dedup_by(|a, b| (a[0] - b[0]).abs() < 0.5);
    for [at, radius] in tubes {
        let radius = radius.min(height / 2.0);
        let mut tube = Solid::default();
        tube.tube(generic.housing, [radius * 0.45, radius], [0.0, edge - front]);
        solid.tip(tube.moved([at, 0.0, 0.0]), [edge, height / 2.0]);
    }
}

/// A round sensor: a base with its pins, a steel can, and mesh or a small hole over the opening.
fn can(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let radius = length.min(width) / 2.0;
    legs(generic, solid, [length, width], 1.0);
    let base = 1.0 + height * 0.25;
    solid.cylinder(colour::BODY, [0.0, 0.0], [radius; 2], [1.0, base]);
    solid.cylinder(colour::TIN, [0.0, 0.0], [radius * 0.96; 2], [base, height - 0.5]);
    if generic.name.contains("MQ-") {
        solid.cylinder(MESH, [0.0, 0.0], [radius * 0.8, radius * 0.7], [height - 0.5, height]);
    } else {
        solid.cylinder(
            colour::TIN,
            [0.0, 0.0],
            [radius * 0.96, radius * 0.9],
            [height - 0.5, height],
        );
        solid.cylinder(colour::HOLE, [0.0, 0.0], [radius * 0.25; 2], [height, height + 0.02]);
    }
}

/// A current transducer: a block with the conductor inside, or a ring around the opening for a cable or a bar.
pub(super) fn transducer(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let ring = generic
        .drawing
        .circles
        .first()
        .filter(|(_, r)| *r > length.min(width) * 0.35);
    let Some((at, radius)) = ring.copied() else {
        return block(generic, solid);
    };
    legs(generic, solid, [length, width], 0.3);
    for outline in &generic.drawing.loops {
        solid.prism(generic.housing, outline, [0.3, height * 0.3]);
    }
    let mut round = Solid::default();
    round.tube(generic.housing, [radius * 0.55, radius], [0.3, height]);
    solid.join(round.moved([at[0], at[1], 0.0]));
}

/// An antenna: a coil of wire, a ceramic patch, or a chip.
pub(super) fn antenna(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    legs(generic, solid, [length, width], 0.1);
    if generic.name.contains("SW868") {
        // Turns of enamelled wire along x, with the end that goes into the board at the pad.
        let end = generic.terminals.first().map_or(-1.0, |t| t.at[0].signum());
        let (from, wire, radius) = (-x + 5.0, 0.8, y);
        let turns = ((x - from) / 1.6).floor() as i32;
        for i in 0..turns {
            let mut turn = Solid::default();
            turn.tube(colour::COPPER, [radius - wire, radius], [0.0, wire]);
            let at = (from + f64::from(i) * 1.6) * -end;
            let mut laid = Solid::default();
            laid.lay(turn, false);
            solid.join(laid.moved([if end < 0.0 { at } else { at - wire }, 0.0, radius]));
        }
        let (a, b) = (end * x, -end * from);
        solid.cuboid(colour::COPPER, [a.min(b), -0.4, 0.1], [a.max(b), 0.4, 0.9]);
        return;
    }
    let ceramic = generic.housing;
    solid.moulded(ceramic, [0.0, 0.0], [length, width], [0.1, height], 0.1);
    if length.min(width) > 10.0 {
        solid.cuboid(
            colour::TIN,
            [-x * 0.8, -y * 0.8, height],
            [x * 0.8, y * 0.8, height + 0.03],
        );
        if let Some(t) = generic.terminals.first() {
            solid.ball(colour::TIN, [t.at[0], t.at[1], height], 1.0, true);
        }
    } else {
        ends(generic, solid, height);
    }
}

/// A chip with a terminal at each of its pads: resistor arrays, baluns and attenuators.
pub(super) fn chip_array(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    solid.cuboid(
        colour::WHITE,
        [-length / 2.0, -width / 2.0, 0.03],
        [length / 2.0, width / 2.0, height * 0.85],
    );
    let inner = [length * 0.9, width * 0.7].map(|v| v / 2.0);
    solid.cuboid(
        generic.housing,
        [-inner[0], -inner[1], height * 0.85],
        [inner[0], inner[1], height],
    );
    ends(generic, solid, height * 0.95);
}

/// The tinned ends of a chip, around its edge at each pad.
fn ends(generic: &Generic, solid: &mut Solid, high: f64) {
    let [length, width, _] = generic.mm();
    let edge = [length / 2.0 + 0.02, width / 2.0 + 0.02];
    for t in &generic.terminals {
        let axis = usize::from(edge[0] - t.at[0].abs() > edge[1] - t.at[1].abs());
        let side = t.at[axis].signum();
        let (mut min, mut max) = ([0.0; 2], [0.0; 2]);
        let wide = t.half[1 - axis] * 0.8;
        min[1 - axis] = (t.at[1 - axis] - wide).max(-edge[1 - axis]);
        max[1 - axis] = (t.at[1 - axis] + wide).min(edge[1 - axis]);
        let inner = (t.at[axis].abs() - t.half[axis] * 0.6).clamp(0.0, edge[axis] * 0.85);
        let (a, b) = (side * edge[axis], side * inner);
        (min[axis], max[axis]) = (a.min(b), a.max(b));
        solid.cuboid(colour::TIN, [min[0], min[1], 0.0], [max[0], max[1], high + 0.02]);
    }
}
