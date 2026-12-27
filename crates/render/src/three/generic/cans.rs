//! Metal cans with their leads in a circle, such as TO-5 and TO-18, crystals in a thin can, and the small moulded TO-92.

use std::f64::consts::{FRAC_PI_4, PI, TAU};

use super::{
    Form, Generic,
    cases::pin_radius,
    solid::{Solid, colour},
    through_hole::PIN_BELOW,
};

/// A can on its flange, with the tab that marks lead 1. The name says when there is a window or a lens in its top.
pub(super) fn can(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let radius = length.min(width) / 2.0;
    let (stand, flange) = (0.4, 0.8);
    for t in &generic.terminals {
        let thin = pin_radius(t).min(0.25);
        solid.cylinder(colour::GOLD, t.at, [thin, thin], [-PIN_BELOW, stand + 0.1]);
    }
    // The tab makes the box of an outline longer on its side.
    let centre = [(length / 2.0 - radius).max(0.0), 0.0];
    if let Some(angle) = tab(generic, centre) {
        let mut tab = Solid::default();
        tab.cuboid(colour::BAND, [radius * 0.9, -0.4, stand], [radius + 0.9, 0.4, flange]);
        let (sin, cos) = (angle.sin() as f32, angle.cos() as f32);
        let turn = |[x, y, z]: [f32; 3]| [x * cos - y * sin, x * sin + y * cos, z];
        solid.add(
            tab,
            |at| {
                let [x, y, z] = turn(at);
                [x + centre[0] as f32, y, z]
            },
            turn,
        );
    }
    solid.cylinder(colour::BAND, centre, [radius, radius], [stand, flange]);
    let can = radius * 0.9;
    let lens = generic.name.contains("LENS");
    let top = if lens { height - can * 0.7 } else { height };
    solid.cylinder(colour::BAND, centre, [can, can], [flange, top - 0.15]);
    solid.cylinder(colour::BAND, centre, [can, can - 0.15], [top - 0.15, top]);
    if lens {
        solid.ball(colour::WHITE, [centre[0], centre[1], top], can * 0.7, true);
    } else if generic.name.contains("WINDOW") {
        solid.cylinder(colour::HOLE, centre, [can * 0.8, can * 0.8], [top, top + 0.02]);
    }
}

/// The angle of the tab around the middle of a can: at lead 1 of two, and half a right angle before lead 1 of more.
fn tab(generic: &Generic, centre: [f64; 2]) -> Option<f64> {
    let angle = |number: &str| {
        let t = generic.terminals.iter().find(|t| &*t.number == number)?;
        Some((t.at[1] - centre[1]).atan2(t.at[0] - centre[0]))
    };
    let first = angle("1")?;
    if generic.terminals.len() < 3 {
        return Some(first);
    }
    let on = (angle("2")? - first).rem_euclid(TAU);
    Some(if on < PI { first - FRAC_PI_4 } else { first + FRAC_PI_4 })
}

/// A crystal in a thin can that lies on the board, with both leads at one end.
pub(super) fn crystal(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let radius = (height - 0.1) / 2.0;
    let whole = [[-length / 2.0, -width / 2.0], [length / 2.0, width / 2.0]];
    // The can is the rectangle in the drawing, and what is behind it are the leads.
    let [min, max] = generic.drawing.boxes().next().unwrap_or(whole);
    let (middle, long) = ((min[0] + max[0]) / 2.0, max[1] - min[1]);
    let mut can = Solid::default();
    can.cylinder(colour::BAND, [0.0, 0.0], [radius * 0.85, radius], [0.0, radius * 0.3]);
    can.cylinder(
        colour::BAND,
        [0.0, 0.0],
        [radius; 2],
        [radius * 0.3, long - radius * 0.3],
    );
    can.cylinder(
        colour::BAND,
        [0.0, 0.0],
        [radius, radius * 0.85],
        [long - radius * 0.3, long],
    );
    solid.lay(can.moved([radius + 0.1, middle, min[1]]), true);
    let thin = (radius * 0.2).min(0.15);
    for t in &generic.terminals {
        let [x, y] = t.at;
        if y <= max[1] {
            // A pad under the can, or beside it for a strap, holds it down.
            let [low, high] = [y - t.half[1] * 0.6, y + t.half[1] * 0.6];
            let edge = if t.half[0] > radius {
                radius * 0.5
            } else {
                t.half[0] * 0.8
            };
            solid.cuboid(colour::TIN, [x - edge, low, 0.0], [x + edge, high, 0.15]);
            continue;
        }
        let near = middle + (x - middle).signum() * radius * 0.45;
        let up = radius + 0.1;
        solid.cuboid(
            colour::TIN,
            [near.min(x) - thin, max[1], up - thin],
            [near.max(x) + thin, max[1] + 2.0 * thin, up + thin],
        );
        solid.cuboid(
            colour::TIN,
            [x - thin, max[1], up - thin],
            [x + thin, y + thin, up + thin],
        );
        let below = if t.hole { -PIN_BELOW } else { 0.0 };
        solid.cuboid(
            colour::TIN,
            [x - thin, y - thin, below],
            [x + thin, y + thin, up + thin],
        );
    }
}

/// A TO-92: a round body cut flat on one side, standing on its leads, or lying with them bent down.
pub(super) fn small(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let lying = generic.form != Form::Upright;
    let half = length / 2.0;
    let deep = if lying { height } else { width };
    let cut = half * 0.45;
    let section = vec![
        [-half, 0.0],
        [half, 0.0],
        [half, deep - cut.min(deep * 0.5)],
        [half - cut, deep],
        [cut - half, deep],
        [-half, deep - cut.min(deep * 0.5)],
    ];
    let long = if lying { LONG } else { height - 1.5 };
    let mut body = Solid::default();
    body.loft(colour::BODY, &[(0.0, section.clone()), (long, section)], false);
    let front = -width / 2.0;
    if lying {
        let end = (front + long) as f32;
        solid.add(body, |[x, y, z]| [x, end - z, y], |[x, y, z]| [x, -z, y]);
    } else {
        // Its flat side is drawn at the back.
        let back = (width / 2.0) as f32;
        solid.add(body, |[x, y, z]| [-x, back - y, z + 1.5], |[x, y, z]| [-x, -y, z]);
    }
    for t in &generic.terminals {
        let [x, y] = t.at;
        let half = 0.22;
        if lying {
            let z = deep * 0.4;
            solid.cuboid(
                colour::TIN,
                [x - half, front + long - 0.1, z - half],
                [x + half, y + half, z + half],
            );
            solid.cuboid(
                colour::TIN,
                [x - half, y - half, -PIN_BELOW],
                [x + half, y + half, z + half],
            );
        } else {
            solid.cuboid(colour::TIN, [x - half, y - half, -PIN_BELOW], [x + half, y + half, 1.6]);
        }
    }
}

/// How long the plastic of a TO-92 is along its leads, as NXP's drawing of SOT54 has it.
const LONG: f64 = 4.95;
