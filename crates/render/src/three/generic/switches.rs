//! Switches: keys of a keyboard, tactile, slide and rocker switches.

use super::{
    Family, Form, Generic, Source,
    cases::legs,
    solid::{Solid, colour, rectangle},
};

/// A switch. One that is worked from the side has its lever towards the front, negative y.
pub(super) fn switch(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    match generic.family {
        Family::KeySwitch => key(generic, solid),
        Family::TactileSwitch => return tactile(generic, solid),
        _ if generic.form == Form::Flat => sideways(generic, solid),
        Family::RockerSwitch => {
            let (x, y) = (length / 2.0, width / 2.0);
            let body = height * 0.7;
            solid.cuboid(generic.housing, [-x, -y, 0.1], [x, y, body]);
            // The rocker is pressed down at one end.
            let base = rectangle([0.0, 0.0], [length * 0.8, width * 0.7]);
            let mut wedge = Solid::default();
            wedge.loft(colour::WHITE, &[(0.0, base.clone()), (1.0, base)], false);
            let rise = |[x, y, z]: [f32; 3]| {
                let end = (f64::from(x) / length + 0.4) / 0.8;
                [x, y, (body + f64::from(z) * (0.1 + end * 0.9) * (height - body)) as f32]
            };
            solid.add(wedge, rise, |normal| normal);
        }
        _ => slide(generic, solid),
    }
    legs(generic, solid, [length, width], 0.1);
}

/// A slide switch: a metal case with a window, and the slider at one end of that.
fn slide(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    let body = height * 0.6;
    solid.cuboid(colour::BODY, [-x, -y, 0.1], [x, y, body * 0.3]);
    solid.cuboid(generic.housing, [-x, -y, body * 0.3], [x, y, body]);
    let middle = [[-x * 0.5, -y * 0.45], [x * 0.5, y * 0.45]];
    let [min, max] = generic.drawing.window([length, width]).unwrap_or(middle);
    solid.cuboid(colour::HOLE, [min[0], min[1], body], [max[0], max[1], body + 0.02]);
    let end = min[0] + (max[0] - min[0]) * 0.5;
    solid.cuboid(colour::WHITE, [min[0], min[1], body], [end, max[1], height]);
}

/// A switch whose lever comes out of its front: the narrower steps of the drawing are the lever.
fn sideways(generic: &Generic, solid: &mut Solid) {
    let height = generic.mm()[2];
    let steps = &generic.drawing.steps;
    let widest = steps.iter().map(|s| s.wide()).fold(0.0, f64::max);
    for step in steps {
        let (mut z, mut colour) = ([0.1, height], generic.housing);
        if step.wide() < widest * 0.7 {
            (z, colour) = ([height * 0.3, height * 0.7], colour::WHITE);
        }
        solid.cuboid(colour, [step.x[0], step.y[0], z[0]], [step.x[1], step.y[1], z[1]]);
    }
}

/// A keyboard switch: the lower half of its housing in the board's plate, the upper half tapered, and the stem that
/// carries the cap, a cross.
fn key(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (body, plate) = ([length, width], height * 0.33);
    let rim = body.map(|v| v + 0.4);
    solid.cuboid(
        colour::BODY,
        [-length / 2.0, -width / 2.0, 0.0],
        [length / 2.0, width / 2.0, plate],
    );
    solid.moulded(colour::BODY, [0.0, 0.0], rim, [plate, plate + 1.0], 0.2);
    let shoulder = height * 0.76;
    let rings = [
        (plate + 1.0, rectangle([0.0, 0.0], body)),
        (shoulder, rectangle([0.0, 0.0], body.map(|v| v * 0.74))),
    ];
    solid.loft(colour::BODY, &rings, false);
    if generic.name.contains("MATIAS") {
        // Its cap takes a flat blade.
        return solid.cuboid(colour::WHITE, [-2.25, -1.5, shoulder], [2.25, 1.5, height]);
    }
    solid.cuboid(colour::RED, [-3.6, -2.7, shoulder], [3.6, 2.7, shoulder + 0.4]);
    for [a, b] in [[2.05, 0.6], [0.6, 2.05]] {
        solid.cuboid(colour::RED, [-a, -b, shoulder + 0.4], [a, b, height]);
    }
}

/// A tactile switch: a square body under a metal plate, with a plunger as thick as the drawing shows it.
fn tactile(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    // Its rows of legs run along y where the pads gave its sizes, and along x where an outline did.
    let size = match generic.source {
        Source::Outline(_) => [length, width],
        _ => [width, length],
    };
    let [x, y] = size.map(|v| v / 2.0);
    legs(generic, solid, size, 0.3);
    let plate = height * 0.66;
    let sheet = (height * 0.1).min(0.3);
    let stand = sheet;
    solid.cuboid(colour::BODY, [-x, -y, stand], [x, y, plate]);
    solid.cuboid(colour::TIN, [-x, -y, plate], [x, y, plate + sheet]);
    let small = x.min(y);
    let drawn = generic
        .drawing
        .circles
        .iter()
        .find(|(_, r)| *r < small * 0.8 && *r > small * 0.2);
    let (at, plunger) = drawn.copied().unwrap_or(([0.0, 0.0], small * 0.58));
    solid.cylinder(colour::BODY, at, [plunger; 2], [plate + sheet, height]);
}
