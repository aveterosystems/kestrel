//! Bare metal parts on one net: pins, test points, spring contacts and terminals for a bolt.

use super::{
    Family, Generic,
    cases::legs,
    solid::{Solid, colour},
    through_hole::PIN_BELOW,
};

/// A round pin through the board.
fn pin(solid: &mut Solid, at: [f64; 2], radius: f64, top: f64) {
    solid.cylinder(colour::TIN, at, [radius, radius], [-PIN_BELOW, top]);
}

pub(super) fn post(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let through = generic.terminals.iter().any(|t| t.hole);
    let at = generic.terminals.first().map_or([0.0, 0.0], |t| t.at);
    let name = &*generic.name;
    let word = |start: &str| {
        let value = name
            .split(['_', ' '])
            .find_map(|w| w.strip_prefix(start)?.strip_suffix("MM")?.parse::<f64>().ok());
        value.map(|v| v / 2.0)
    };
    match generic.family {
        Family::BoltTerminal => {
            let hole = length.min(width) * 0.36;
            solid.cuboid(
                colour::TIN,
                [-length / 2.0, -width / 2.0, 0.05],
                [length / 2.0, width / 2.0, height * 0.3],
            );
            solid.bored(colour::TIN, [length, width], [0.0, 0.0], hole, [height * 0.3, height]);
            legs(generic, solid, [length, width], 0.05);
        }
        Family::SpringContact => {
            // A leaf bent back over its own foot.
            let (x, y) = (length / 2.0, width / 2.0);
            let sheet = 0.15;
            legs(generic, solid, [length, width], 0.05);
            solid.cuboid(colour::GOLD, [-x * 0.4, -y, 0.0], [x, y, sheet]);
            solid.cuboid(colour::GOLD, [x - sheet, -y, 0.0], [x, y, height * 0.75]);
            solid.cuboid(
                colour::GOLD,
                [-x, -y * 0.8, height * 0.75],
                [x, y * 0.8, height * 0.75 + sheet],
            );
            solid.cuboid(
                colour::GOLD,
                [-x, -y * 0.8, height - sheet],
                [-x * 0.6, y * 0.8, height],
            );
            solid.cuboid(
                colour::GOLD,
                [-x * 0.6 - sheet, -y * 0.8, height * 0.75],
                [-x * 0.6, y * 0.8, height],
            );
        }
        Family::TestPoint if through => {
            // A wire loop on a coloured bead.
            let (radius, wire) = (length.min(width) / 2.0, 0.3);
            pin(solid, at, wire * 1.5, 0.3);
            solid.cylinder(colour::RED, [0.0, 0.0], [radius, radius], [0.2, height * 0.35]);
            let out = radius * 0.7;
            for side in [-1.0, 1.0] {
                let x = side * out;
                solid.cylinder(colour::TIN, [x, 0.0], [wire, wire], [height * 0.35, height - wire]);
            }
            let mut bar = Solid::default();
            bar.cylinder(colour::TIN, [0.0, 0.0], [wire, wire], [-out - wire, out + wire]);
            let mut laid = Solid::default();
            laid.lay(bar, false);
            solid.join(laid.moved([0.0, 0.0, height - wire]));
        }
        Family::TestPoint => {
            // A strap over its pad.
            let (x, y, sheet) = (length / 2.0, width * 0.3, 0.25);
            legs(generic, solid, [length, width], 0.05);
            for side in [-1.0, 1.0] {
                let (a, b) = (side * x, side * (x - sheet));
                solid.cuboid(colour::TIN, [a.min(b), -y, 0.0], [a.max(b), y, height]);
            }
            solid.cuboid(colour::TIN, [-x, -y, height - sheet], [x, y, height]);
        }
        _ => {
            let radius = word("D").unwrap_or(length.min(width) / 2.0);
            pin(solid, at, radius, height);
            if name.contains("FLANGE") {
                solid.cylinder(colour::TIN, at, [radius * 1.6; 2], [0.0, 0.5]);
            }
        }
    }
}
