//! What is turned or slid by hand or with a screwdriver: potentiometers, trimmers, rotary switches and encoders.
//! The footprint's drawing shows where the shaft or the screw is, and how thick.

use super::{
    Family, Form, Generic,
    cases::legs,
    drawing::Step,
    solid::{Solid, circle, colour},
    tails::tails,
};

/// The brass of a trimmer's screw.
const BRASS: ecad_step::Colour = [0.78, 0.62, 0.28, 1.0];

/// A control. One that lies has its shaft towards the front, negative y.
pub(super) fn control(generic: &Generic, solid: &mut Solid) {
    let [length, width, _] = generic.mm();
    match (generic.family, generic.form) {
        (Family::SlidePotentiometer, _) => fader(generic, solid),
        (_, Form::Flat) => lying(generic, solid),
        (Family::Potentiometer | Family::RotaryEncoder, _) => standing(generic, solid),
        _ => trimmer(generic, solid),
    }
    if generic.terminals.iter().any(|t| t.hole) {
        tails(generic, solid, [length, width], &[0.5]);
    } else {
        legs(generic, solid, [length, width], 0.1);
    }
}

/// A body with its shaft up. The largest circle drawn is the bushing or the shaft, or a round body.
fn standing(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    let ganged = ["DUAL", "DOUBLE"].iter().any(|w| generic.name.contains(w));
    let hole = generic.name.contains("HOLE") && !generic.name.contains("MOUNTINGHOLES");
    let body = if hole {
        height
    } else {
        (height * 0.6).min(if ganged { 11.0 } else { 7.0 })
    };
    let small = x.min(y);
    let mut circles = generic.drawing.circles.iter().filter(|(_, r)| *r > small * 0.1);
    let round = circles.clone().find(|(_, r)| *r > small * 0.8);
    let (at, radius) = circles
        .find(|(_, r)| *r <= small * 0.8)
        .copied()
        .unwrap_or((round.map_or([0.0, 0.0], |c| c.0), 3.0));
    let metal = generic.housing;
    match round {
        // The disc of the track, with the strip its pins come from beside it.
        Some((middle, r)) => {
            let floor = body * 0.4;
            solid.cuboid(colour::BODY, [-x, -y.min(*r), 0.0], [x, y, floor]);
            solid.cylinder(metal, *middle, [*r; 2], [floor, body]);
        }
        None => {
            solid.cuboid(colour::BODY, [-x, -y, 0.0], [x, y, body * 0.55]);
            solid.cuboid(metal, [-x, -y, body * 0.55], [x, y, body]);
        }
    }
    if hole {
        solid.cylinder(colour::WHITE, at, [small * 0.5; 2], [body, body + 0.02]);
        solid.cylinder(colour::HOLE, at, [small * 0.33; 2], [body, body + 0.04]);
        return;
    }
    // Shafts are 6 mm thick or less, so what is drawn thicker is the thread around one.
    let shaft = radius.min(3.0);
    let mut foot = body;
    if radius > 3.05 {
        foot = body + ((height - body) * 0.45).min(7.0);
        solid.cylinder(colour::TIN, at, [radius; 2], [body, foot]);
    }
    let flat = foot + (height - foot) * 0.4;
    solid.cylinder(colour::BAND, at, [shaft; 2], [foot, flat]);
    // The knob's screw sits on a flat along the end.
    let cut = |p: [f64; 2]| [p[0], p[1].min(at[1] + shaft * 0.5)];
    let end: Vec<_> = circle(at, shaft).into_iter().map(cut).collect();
    solid.loft(colour::BAND, &[(flat, end.clone()), (height, end)], false);
}

/// A trimmer with its screw on top, or a rotary switch.
fn trimmer(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    let small = x.min(y);
    let top = height - (height * 0.06).min(0.3);
    let round = generic.drawing.circles.iter().find(|(_, r)| *r > small * 0.9);
    match round {
        Some((at, r)) => solid.cylinder(generic.housing, *at, [*r; 2], [0.1, top]),
        None => solid.moulded(generic.housing, [0.0, 0.0], [length, width], [0.1, top], 0.15),
    }
    let screw = generic
        .drawing
        .circles
        .iter()
        .find(|(_, r)| *r <= small * 0.9 && *r > small * 0.1);
    let soft = soft(generic);
    let (at, radius) = match screw {
        Some((at, r)) if soft => (*at, r.max(small * 0.55)),
        Some(found) => *found,
        None => ([0.0, 0.0], small * 0.55),
    };
    let metal = if soft { colour::WHITE } else { BRASS };
    solid.cylinder(metal, at, [radius; 2], [top, height]);
    slot(solid, at, radius, height, soft);
}

/// Whether it is a carbon trimmer for a screwdriver or a plastic shaft, whose rotor is white plastic.
fn soft(generic: &Generic) -> bool {
    generic.family == Family::RotarySwitch || ["PIHER", "ACP_", "RUNTRON"].iter().any(|m| generic.name.contains(m))
}

/// The slot of a screw, or the cross in a rotor.
fn slot(solid: &mut Solid, at: [f64; 2], radius: f64, top: f64, cross: bool) {
    let (long, thin) = (radius * 0.8, radius * 0.16);
    let mut bar = |a: f64, b: f64| {
        solid.cuboid(
            colour::HOLE,
            [at[0] - a, at[1] - b, top],
            [at[0] + a, at[1] + b, top + 0.02],
        );
    };
    bar(long, thin);
    if cross {
        bar(thin, long);
    }
}

/// A control that lies: each step the drawing shows is a box where it is as wide as the body, or else a part of the
/// shaft.
fn lying(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let whole = [Step {
        x: [-length / 2.0, length / 2.0],
        y: [-width / 2.0, width / 2.0],
    }];
    let steps = if generic.drawing.steps.is_empty() {
        &whole[..]
    } else {
        &generic.drawing.steps
    };
    let widest = steps.iter().map(Step::wide).fold(0.0, f64::max);
    let trimmer = generic.family == Family::Trimmer;
    let mut part = Solid::default();
    // Built with the front up: what is nearest to it is highest.
    for step in steps {
        let z = [-step.y[1], -step.y[0]];
        let middle = (step.x[0] + step.x[1]) / 2.0;
        let round = matches!(generic.family, Family::VibrationMotor | Family::AudioPlug);
        if step.wide() > widest * 0.7 && !round {
            let y = height / 2.0;
            part.cuboid(generic.housing, [step.x[0], -y, z[0]], [step.x[1], y, z[1]]);
            continue;
        }
        let radius = (step.wide() / 2.0).min(height / 2.0);
        let metal = if trimmer { BRASS } else { colour::BAND };
        part.cylinder(metal, [middle, 0.0], [radius; 2], z);
    }
    let front = -steps.first().map_or(-width / 2.0, |s| s.y[0]);
    if trimmer && steps.first().is_some_and(|s| s.wide() > widest * 0.7) {
        // The rotor in the middle of the front. A thin upright trimmer is as round as its housing is wide.
        let soft = soft(generic);
        let radius = length.min(height) * if soft { 0.34 } else { 0.2 };
        part.cylinder(
            if soft { colour::WHITE } else { BRASS },
            [0.0, 0.0],
            [radius; 2],
            [front, front + 0.02],
        );
        slot(&mut part, [0.0, 0.0], radius, front + 0.02, soft);
    }
    solid.tip(part, [0.0, height / 2.0]);
}

/// A slide potentiometer: a long metal box with a slot, and the lever in the middle of it.
fn fader(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    let body = 6.6_f64.min(height * 0.5);
    solid.cuboid(generic.housing, [-x, -y, 0.0], [x, y, body]);
    solid.cuboid(colour::HOLE, [-x * 0.8, -0.8, body], [x * 0.8, 0.8, body + 0.02]);
    solid.cuboid(colour::BAND, [-2.0, -0.5, body], [2.0, 0.5, height]);
}
