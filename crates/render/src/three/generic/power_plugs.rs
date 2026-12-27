//! Connectors with a round contact for each pole: XT and MR plugs for batteries, and banana sockets.
//! Each is built with its opening up, and laid on its back when its mate comes from the side.

use super::{
    Family, Form, Generic,
    solid::{Solid, colour},
    tails::{Contacts, tails},
};

/// The housing of an XT60.
pub(super) const YELLOW: ecad_step::Colour = [0.93, 0.7, 0.05, 1.0];

/// A housing with a round contact for each pole. A mate from the side comes from the front, which is towards
/// negative y.
pub(super) fn poles(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let side = generic.form != Form::Upright;
    let [deep, thick] = if side { [width, height] } else { [height, width] };
    let banana = generic.family == Family::BananaSocket;
    let contacts = Contacts::new(generic);
    // Sockets on pins at the back have their poles spread over the housing.
    let mut poles = contacts.along.clone();
    if banana && side {
        poles = vec![0.0];
    }
    let pitch = poles
        .windows(2)
        .map(|p| p[1] - p[0])
        .fold(length.min(thick * 1.5), f64::min);
    let middle = poles.iter().sum::<f64>() / poles.len().max(1) as f64;
    let radius = if banana { 2.0 } else { (pitch * 0.25).min(thick * 0.3) };
    let plug = !banana && ["-M_", "-MB_", "-M "].iter().any(|end| generic.name.contains(end));
    let mut part = Solid::default();
    let floor = deep * 0.4;
    let [x, y] = [length / 2.0, thick / 2.0];
    part.cuboid(generic.housing, [-x, -y, 0.0], [x, y, floor]);
    if plug {
        let wall = (thick * 0.12).max(0.6);
        part.pierced(
            generic.housing,
            [length, thick],
            [&[0.0], &[0.0]],
            [x - wall, y - wall],
            [floor, deep],
        );
        for at in poles {
            part.cylinder(colour::GOLD, [at - middle, 0.0], [radius; 2], [floor, deep * 0.9]);
        }
    } else {
        let one = length / poles.len().max(1) as f64;
        for (i, at) in poles.iter().enumerate() {
            // The housing is cut half way between two poles.
            let place = (i as f64 + 0.5) * one - x;
            let mut cell = Solid::default();
            let hole = [at - middle - place, 0.0];
            let colour = if banana && i % 2 == 0 {
                colour::RED
            } else {
                generic.housing
            };
            cell.bored(colour, [one, thick], hole, radius * 1.25, [floor, deep]);
            cell.cylinder(colour::HOLE, hole, [radius * 0.8; 2], [floor, floor + 0.01]);
            solid_ring(&mut cell, hole, [radius, radius * 1.25], [floor, deep * 0.93]);
            part.join(cell.moved([place, 0.0, 0.0]));
        }
    }
    if side {
        solid.tip(part, [width / 2.0, thick / 2.0]);
    } else {
        solid.join(part);
    }
    tails(generic, solid, [length, width], &[0.5]);
}

/// The contact of a socket: a gold tube in its hole.
fn solid_ring(solid: &mut Solid, at: [f64; 2], radii: [f64; 2], z: [f64; 2]) {
    let mut ring = Solid::default();
    ring.tube(colour::GOLD, radii, z);
    solid.join(ring.moved([at[0], at[1], 0.0]));
}
