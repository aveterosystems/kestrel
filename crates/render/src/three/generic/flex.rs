//! Connectors for flat and flexible cables: a slot in the front, or in the top, and the flap that holds the cable.

use super::{
    Form, Generic,
    solid::{Solid, colour},
    strips::trough,
    tails::{Contacts, tails},
};

/// A connector for a flat cable. One that lies has its slot at the front, away from the pads of its contacts, with the
/// flap over it.
pub(super) fn flex(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let contacts = Contacts::new(generic);
    let first = contacts.along.first().unwrap_or(&0.0) - contacts.pitch;
    let last = contacts.along.last().unwrap_or(&0.0) + contacts.pitch;
    let slot = (last - first).clamp(length * 0.4, length * 0.9);
    let half = contacts.pitch * 0.2;
    let (x, y) = (length / 2.0, width / 2.0);
    let colour = generic.housing;
    if generic.form == Form::Upright {
        let open = (width * 0.3).clamp(0.6, 1.2);
        trough(
            generic,
            solid,
            [length, width],
            [slot, open],
            [0.05, height * 0.2, height * 0.85],
        );
        for at in &contacts.along {
            solid.cuboid(
                colour::GOLD,
                [at - half, open / 2.0 - 0.1, height * 0.2],
                [at + half, open / 2.0, height * 0.8],
            );
        }
        // Its collar slides up to let the cable in.
        solid.pierced(
            FLAP,
            [length, width * 0.86],
            [&[0.0], &[0.0]],
            [slot / 2.0, open / 2.0],
            [height * 0.85, height],
        );
    } else {
        let (low, high) = (height * 0.3, height * 0.6);
        let back = y - width * 0.35;
        solid.cuboid(colour, [-x, -y, 0.05], [x, y, low]);
        solid.cuboid(colour, [-x, back, low], [x, y, height]);
        for end in [-1.0, 1.0] {
            let (a, b) = (end * x, end * slot / 2.0);
            solid.cuboid(colour, [a.min(b), -y, low], [a.max(b), back, height * 0.95]);
        }
        solid.cuboid(FLAP, [-slot / 2.0, 0.1 - y, high], [slot / 2.0, back + 0.05, height]);
        for at in &contacts.along {
            solid.cuboid(colour::GOLD, [at - half, 0.15 - y, low], [at + half, back, low + 0.08]);
        }
    }
    tails(generic, solid, [length, width], &[0.1]);
}

/// The dark brown of most makers' flaps.
const FLAP: ecad_step::Colour = [0.24, 0.16, 0.12, 1.0];
