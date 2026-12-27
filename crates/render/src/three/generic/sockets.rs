//! Packages that stand in two rows of holes, and the sockets that take a package: DIP, SIP, and sockets for DIP and PLCC.
//! As in `leaded`, x is across the rows of leads and y along them.

use super::{
    Generic,
    cases::{foot, pin_radius},
    solid::{Solid, colour},
    tails::Contacts,
    through_hole::PIN_BELOW,
};

/// A dual in-line package: a moulded body with a notch at the end of pin 1, and leads that leave its sides and go down
/// through the board.
pub(super) fn dual_in_line(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let stand = 0.5;
    let middle = stand + (height - stand) * 0.45;
    // Those brazed to the side of a ceramic body have a metal lid.
    let ceramic = generic.name.contains("SIDEBRAZED");
    let body = if ceramic { colour::CERAMIC } else { generic.housing };
    let across = generic.terminals.iter().map(|t| t.at[0].abs()).fold(0.0, f64::max);
    // Some drawings show the body as wide as its rows of holes.
    let wide = width.min(2.0 * across - 0.8).max(width * 0.5);
    solid.moulded(body, [0.0, 0.0], [wide, length], [stand, height], 0.25);
    if ceramic {
        let lid = [wide * 0.7, length * 0.6];
        solid.moulded(colour::GOLD, [0.0, 0.0], lid, [height, height + 0.2], 0.05);
    }
    for t in &generic.terminals {
        if !t.hole {
            foot(t, solid, [wide, length], middle, stand);
            continue;
        }
        let half = (t.half[1] * 0.35).clamp(0.2, 0.6);
        let (out, [x, y]) = (t.at[0].signum(), t.at);
        solid.cuboid(
            colour::TIN,
            [x - 0.13, y - 0.23, -PIN_BELOW],
            [x + 0.13, y + 0.23, stand],
        );
        solid.cuboid(
            colour::TIN,
            [x - 0.13, y - half, stand],
            [x + 0.13, y + half, middle + 0.13],
        );
        let (a, b) = (x, out * (wide / 2.0 - 0.05));
        solid.cuboid(
            colour::TIN,
            [a.min(b), y - half, middle - 0.13],
            [a.max(b), y + half, middle + 0.13],
        );
    }
    let end = generic.first().map_or(1.0, |t| t.at[1].signum()) * length / 2.0;
    let notch = (wide * 0.13).min(1.2);
    let (a, b) = (end, end - end.signum() * notch);
    solid.cuboid(
        colour::MARK,
        [-notch, a.min(b), height],
        [notch, a.max(b), height + 0.02],
    );
}

/// A single in-line package: a flat body that stands on its row of pins.
pub(super) fn single_in_line(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    solid.moulded(generic.housing, [0.0, 0.0], [length, width], [0.5, height], 0.15);
    for t in &generic.terminals {
        let half = pin_radius(t).min(0.3);
        let [x, y] = t.at;
        solid.cuboid(colour::TIN, [x - half, y - half, -PIN_BELOW], [x + half, y + half, 0.6]);
    }
}

/// A socket: a frame with a contact for each lead, open in the middle. That for a PLCC has a deep well for the
/// package, with its contacts on the walls.
pub(super) fn socket(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y) = (width / 2.0, length / 2.0);
    if generic.name.contains("PLCC") {
        let wall = 2.6;
        let well = [x - wall, y - wall];
        solid.cuboid(generic.housing, [-x, -y, 0.2], [x, y, 1.2]);
        solid.pierced(generic.housing, [width, length], [&[0.0], &[0.0]], well, [1.2, height]);
        let pitch = 1.27;
        for (axis, reach) in [(0, well[1]), (1, well[0])] {
            let count = ((2.0 * reach - 2.0) / pitch) as i32;
            for i in 0..=count {
                let along = (f64::from(i) - f64::from(count) / 2.0) * pitch;
                for side in [-1.0, 1.0] {
                    let (a, b) = (side * well[axis], side * (well[axis] - 0.3));
                    let (mut min, mut max) = ([along - 0.3; 3], [along + 0.3; 3]);
                    (min[axis], max[axis]) = (a.min(b), a.max(b));
                    (min[2], max[2]) = (1.2, height * 0.9);
                    solid.cuboid(colour::GOLD, min, max);
                }
            }
        }
    } else {
        let rows: Vec<f64> = generic.terminals.iter().map(|t| t.at[0]).collect();
        let (left, right) = (
            rows.iter().fold(0.0, |a, b| f64::min(a, *b)),
            rows.iter().fold(0.0, |a, b| f64::max(a, *b)),
        );
        // The frame reaches around the holes, whatever the drawing shows of the package in it.
        let x = x.max(right.abs().max(left.abs()) + 1.27).min(x + 2.5);
        let inner = (right.min(-left) - 1.27).max(0.5);
        let bar = [-inner, inner];
        for end in [-1.0, 1.0] {
            let (a, b) = (end * y, end * (y - 1.6));
            solid.cuboid(generic.housing, [bar[0], a.min(b), 0.4], [bar[1], a.max(b), height]);
        }
        let mut along: Vec<f64> = generic.terminals.iter().map(|t| t.at[1]).collect();
        along.sort_by(f64::total_cmp);
        along.dedup_by(|a, b| (*a - *b).abs() < 0.1);
        for side in [-1.0, 1.0] {
            let mut frame = Solid::default();
            let wide = x - inner;
            frame.cuboid(generic.housing, [-wide / 2.0, -y, 0.4], [wide / 2.0, y, height * 0.5]);
            frame.pierced(
                generic.housing,
                [wide, length],
                [&[0.0], &along],
                [0.45, 0.45],
                [height * 0.5, height],
            );
            for at in &along {
                frame.cuboid(
                    colour::GOLD,
                    [-0.4, at - 0.4, height * 0.5],
                    [-0.2, at + 0.4, height * 0.95],
                );
            }
            solid.join(frame.moved([side * (x + inner) / 2.0, 0.0, 0.0]));
        }
    }
    for t in &generic.terminals {
        if t.hole {
            let half = pin_radius(t).min(0.3);
            let [x, y] = t.at;
            solid.cuboid(colour::TIN, [x - half, y - half, -PIN_BELOW], [x + half, y + half, 0.5]);
        } else {
            foot(t, solid, [width, length], 0.8, 0.2);
        }
    }
}

/// A lever socket that takes a package without force: a block with a row of slots on either side, and its lever.
pub(super) fn lever_socket(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let contacts = Contacts::new(generic);
    let (x, y) = (length / 2.0, width / 2.0);
    solid.moulded(generic.housing, [0.0, 0.0], [length, width], [0.5, height * 0.8], 0.4);
    for along in &contacts.along {
        for row in &contacts.rows {
            solid.cuboid(
                colour::HOLE,
                [along - 0.4, row - 1.0, height * 0.8],
                [along + 0.4, row + 1.0, height * 0.8 + 0.02],
            );
        }
    }
    solid.cuboid(
        colour::TIN,
        [-x, y - 1.6, height * 0.8],
        [x * 0.2, y - 0.6, height * 0.8 + 1.0],
    );
    solid.cuboid(generic.housing, [-x, y - 2.2, height * 0.8], [-x + 4.0, y, height]);
    for t in &generic.terminals {
        let half = pin_radius(t).min(0.3);
        let [x, y] = t.at;
        solid.cuboid(colour::TIN, [x - half, y - half, -PIN_BELOW], [x + half, y + half, 0.6]);
    }
}
