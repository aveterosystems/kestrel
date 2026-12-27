//! Jacks with a round opening: for audio plugs, power plugs, XLR and speakON, power DIN and optical fibre.
//! Each is built with its opening up, and laid on its back when the plug comes from the side.

use super::{
    Family, Form, Generic,
    solid::{Solid, circle, colour},
    tails::tails,
};

/// What tells one kind of jack from another, in millimetres.
struct Opening {
    /// The diameter of the hole for the plug.
    bore: f64,
    /// How far a round nose stands out of the body, and its diameter.
    nose: [f64; 2],
    /// How far the plate at the front is wider than the body behind it on each side, and how thick it is.
    plate: [f64; 2],
    /// The contacts seen in the opening: where, and their radius.
    pins: Vec<[f64; 2]>,
    pin: f64,
    /// What fills the opening, but for the holes of the contacts: the front of a female insert.
    insert: bool,
    /// A core that stands in the middle of the opening, by its radius.
    core: f64,
    metal: ecad_step::Colour,
}

/// A jack. A plug from the side comes from the front, which is towards negative y.
pub(super) fn jack(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let side = generic.form != Form::Upright;
    let [deep, thick] = if side { [width, height] } else { [height, width] };
    let mut jack = Solid::default();
    body(
        generic,
        &opening(generic, [length, thick, deep]),
        &mut jack,
        [length, thick, deep],
    );
    if side {
        solid.tip(jack, [width / 2.0, thick / 2.0]);
    } else {
        solid.join(jack);
    }
    tails(generic, solid, [length, width], &[0.3]);
}

fn opening(generic: &Generic, [length, thick, deep]: [f64; 3]) -> Opening {
    let small = length.min(thick);
    let plain = Opening {
        bore: (small * 0.6).min(6.4),
        nose: [0.0, 0.0],
        plate: [0.0, 0.0],
        pins: vec![],
        pin: 0.5,
        insert: false,
        core: 0.0,
        metal: colour::TIN,
    };
    let ring = |count: usize, radius: f64| {
        circle([0.0, 0.0], radius)
            .into_iter()
            .step_by(24 / count.clamp(1, 24))
            .take(count)
            .collect::<Vec<_>>()
    };
    let name = &*generic.name;
    match generic.family {
        Family::AudioJack if name.contains("6.35MM") => Opening {
            bore: 6.4,
            nose: [(deep * 0.25).min(9.0), 11.2_f64.min(small)],
            ..plain
        },
        Family::AudioJack => Opening {
            bore: 3.6,
            nose: [(deep * 0.17).min(3.6), 6.0_f64.min(small)],
            ..plain
        },
        Family::Xlr if name.contains("SPEAKON") => Opening {
            bore: 21.0,
            plate: [1.0, 2.2],
            core: 6.5,
            ..plain
        },
        Family::Xlr => Opening {
            bore: (small - 4.0).min(19.0),
            plate: [1.0, 2.2],
            // The contacts of a plug for three or five poles are on a circle.
            pins: ring(
                if name.contains("5") && !name.contains("6.35") {
                    5
                } else {
                    3
                },
                5.1,
            ),
            pin: 1.2,
            insert: !name.contains("NC3M") && !name.contains("NC4M") && !name.contains("NC5M"),
            core: if name.contains("6.35") { -3.2 } else { 0.0 },
            ..plain
        },
        Family::DinSocket => Opening {
            bore: small * 0.75,
            pins: ring(3, small * 0.18),
            ..plain
        },
        Family::FibreJack => Opening {
            bore: small * 0.55,
            core: small * 0.12,
            ..plain
        },
        _ => Opening {
            bore: (small * 0.72).min(6.4),
            pins: vec![[0.0, 0.0]],
            pin: (small * 0.11).min(1.05),
            ..plain
        },
    }
}

fn body(generic: &Generic, opening: &Opening, solid: &mut Solid, [length, thick, deep]: [f64; 3]) {
    let colour = generic.housing;
    let [out, nose] = opening.nose;
    let radius = opening.bore / 2.0;
    let front = deep - out;
    let floor = (deep * 0.25).max(front - 14.0);
    let [rim, plate] = opening.plate;
    let back = [length - 2.0 * rim, thick - 2.0 * rim];
    let corner = [back[0] / 2.0, back[1] / 2.0];
    solid.cuboid(colour, [-corner[0], -corner[1], 0.0], [corner[0], corner[1], floor]);
    // Behind its square front a power jack is round above.
    let square = if generic.family == Family::PowerJack {
        (front - 3.5).max(floor)
    } else {
        floor
    };
    if square > floor {
        let half = corner[0].min(corner[1]);
        solid.tube(colour, [radius, half], [floor, square]);
        solid.cuboid(colour, [-corner[0], -corner[1], floor], [corner[0], -radius, square]);
        for [a, b] in [[-corner[0], -radius], [radius, corner[0]]] {
            solid.cuboid(colour, [a, -corner[1], floor], [b, 0.0, square]);
        }
    }
    solid.bored(colour, back, [0.0, 0.0], radius, [square, front - plate]);
    if plate > 0.0 {
        solid.bored(colour, [length, thick], [0.0, 0.0], radius, [front - plate, front]);
        let at = [length / 2.0 - 3.0, thick / 2.0 - 3.0];
        for way in [1.0, -1.0] {
            solid.cylinder(colour::HOLE, [at[0], at[1] * way], [1.5, 1.5], [front, front + 0.02]);
            solid.cylinder(colour::HOLE, [-at[0], at[1] * way], [1.5, 1.5], [front, front + 0.02]);
        }
    }
    if out > 0.0 {
        let metal = if generic.name.contains("SMT") || out < 3.0 {
            colour
        } else {
            opening.metal
        };
        solid.tube(metal, [radius, nose / 2.0], [front, deep]);
    }
    if opening.insert {
        solid.cylinder(colour::GREY, [0.0, 0.0], [radius, radius], [floor, front - 1.0]);
        for at in &opening.pins {
            solid.cylinder(colour::HOLE, *at, [opening.pin * 1.2; 2], [front - 1.0, front - 0.98]);
        }
        // The hole for a jack plug in the middle of a combined one.
        if opening.core < 0.0 {
            solid.cylinder(
                colour::HOLE,
                [0.0, 0.0],
                [-opening.core; 2],
                [front - 1.0, front - 0.98],
            );
        } else if generic.family == Family::Xlr {
            // The lever that lets go of the plug.
            let y = thick / 2.0;
            solid.cuboid(colour::BAND, [-4.0, y - 2.4, front], [4.0, y - 0.4, front + 0.4]);
        }
        return;
    }
    if opening.core > 0.0 {
        solid.cylinder(colour::GREY, [0.0, 0.0], [opening.core; 2], [floor, front - 1.5]);
    }
    for at in &opening.pins {
        solid.cylinder(opening.metal, *at, [opening.pin; 2], [floor, front - 1.5]);
    }
}
