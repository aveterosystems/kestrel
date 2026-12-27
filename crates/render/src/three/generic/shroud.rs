//! Headers that take a plug on wires: in a shroud, in a box with a notch, with a lock on one side, or with a cavity
//! for each contact.
//! Each is built with its opening up, and laid on its back when the plug comes from the side.

use super::{
    Family, Form, Generic,
    solid::{Solid, colour},
    tails::{Contacts, tails},
};

/// A header. A plug from the side comes from the front, which is towards negative y.
pub(super) fn header(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let side = generic.form != Form::Upright;
    let [deep, thick] = if side { [width, height] } else { [height, width] };
    let contacts = Contacts::new(generic);
    let rows = rows(&contacts, thick, side);
    let shape = Shape {
        housing: generic.housing,
        size: [length, thick, deep],
        contacts: &contacts,
        rows: &rows,
    };
    let mut shell = Solid::default();
    match generic.family {
        Family::LockHeader => shape.lock(&mut shell),
        Family::CellHeader => shape.cells(&mut shell),
        Family::BarePins => shape.bare(&mut shell),
        Family::DinConnector => shape.din(&mut shell, generic.name.contains("FEMALE")),
        Family::BoxHeader => shape.boxed(&mut shell, if side { 1.0 } else { first_row(generic) }),
        _ => shape.shroud(&mut shell),
    }
    if side {
        solid.tip(shell, [width / 2.0, thick / 2.0]);
    } else {
        solid.join(shell);
    }
    let exits: Vec<f64> = rows.iter().map(|z| thick / 2.0 + z).collect();
    tails(generic, solid, [length, width], &exits);
}

/// The side of the row that contact 1 is in: 1 at the back, -1 at the front.
fn first_row(generic: &Generic) -> f64 {
    let first = generic.first().map_or(1.0, |t| t.at[1]);
    if first < 0.0 { -1.0 } else { 1.0 }
}

/// Where the rows of contacts are across the opening: over their pads if those are under it, or side by side.
fn rows(contacts: &Contacts, thick: f64, side: bool) -> Vec<f64> {
    let count = contacts.rows.len();
    let apart = (thick / (count as f64 + 0.4)).min(contacts.pitch.max(2.0));
    if !side && contacts.rows.iter().all(|y| y.abs() < thick * 0.35) {
        return contacts.rows.clone();
    }
    (0..count)
        .map(|i| (i as f64 - (count as f64 - 1.0) / 2.0) * apart)
        .collect()
}

/// A header with its opening up.
struct Shape<'a> {
    housing: ecad_step::Colour,
    /// Along the contacts, across them, and how deep.
    size: [f64; 3],
    contacts: &'a Contacts,
    rows: &'a [f64],
}

impl Shape<'_> {
    /// Four walls around all contacts, the one at the back with the two gaps that key the plug.
    fn shroud(&self, solid: &mut Solid) {
        let [length, thick, deep] = self.size;
        let wall = (thick * 0.12).clamp(0.25, 1.0);
        let floor = (deep * 0.25).max(0.4);
        let (x, y) = (length / 2.0, thick / 2.0);
        let colour = self.housing;
        let low = floor + (deep - floor) * 0.45;
        solid.cuboid(colour, [-x, -y, 0.0], [x, y, floor]);
        solid.cuboid(colour, [-x, -y, floor], [x, wall - y, deep]);
        for end in [-1.0, 1.0] {
            let (a, b) = (end * x, end * (x - wall));
            solid.cuboid(colour, [a.min(b), wall - y, floor], [a.max(b), y - wall, deep]);
        }
        solid.cuboid(colour, [-x, y - wall, floor], [x, y, low]);
        let gap = (length * 0.12).clamp(0.4, 2.0);
        let inner = x - wall - (length * 0.06).max(0.3);
        solid.cuboid(colour, [-x, y - wall, low], [-inner, y, deep]);
        solid.cuboid(colour, [inner, y - wall, low], [x, y, deep]);
        if inner - gap > 0.2 {
            solid.cuboid(colour, [gap - inner, y - wall, low], [inner - gap, y, deep]);
        }
        self.pins(solid, colour::TIN, [floor, deep * 0.85]);
    }

    /// The box of a ribbon cable's header, with the notch in the middle of the wall on the side `key`. What the part is
    /// longer than its box are latches, folded open.
    fn boxed(&self, solid: &mut Solid, key: f64) {
        let [length, thick, deep] = self.size;
        let along = &self.contacts.along;
        let reach = along.last().unwrap_or(&0.0) - along.first().unwrap_or(&0.0);
        // A box of DIN 41651 is 5.1 mm longer than its contacts at each end.
        let x = (length / 2.0).min(reach / 2.0 + 5.1);
        let y = thick / 2.0;
        let (wall, floor, notch) = (thick * 0.12, deep * 0.28, 2.25_f64.min(x * 0.4));
        let colour = self.housing;
        let mut block = |min: [f64; 2], max: [f64; 2], z: [f64; 2]| {
            solid.cuboid(colour, [min[0], min[1], z[0]], [max[0], max[1], z[1]]);
        };
        block([-x, -y], [x, y], [0.0, floor]);
        for end in [-1.0, 1.0] {
            let (a, b) = (end * x, end * (x - wall));
            block([a.min(b), wall - y], [a.max(b), y - wall], [floor, deep]);
            let (a, b) = (end * x, end * notch);
            let (near, far) = (key * y, key * (y - wall));
            block([a.min(b), near.min(far)], [a.max(b), near.max(far)], [floor, deep]);
            if length / 2.0 > x + 0.5 {
                let (a, b) = (end * (x - wall), end * length / 2.0);
                block([a.min(b), -y * 0.35], [a.max(b), y * 0.35], [floor, floor + 1.6]);
                let (a, b) = (end * (length / 2.0 - 1.4), end * length / 2.0);
                block([a.min(b), -y * 0.6], [a.max(b), y * 0.6], [floor, floor + 2.6]);
            }
        }
        let (near, far) = (-key * y, -key * (y - wall));
        block([-x, near.min(far)], [x, near.max(far)], [floor, deep]);
        self.pins(solid, colour::GOLD, [floor, deep * 0.9]);
    }

    /// A low base with tall pins, and a wall at the back whose ramps lock the plug.
    fn lock(&self, solid: &mut Solid) {
        let [length, thick, deep] = self.size;
        let base = deep * 0.3;
        let (x, y) = (length / 2.0, thick / 2.0);
        let wall = (thick * 0.16).clamp(0.6, 1.4);
        let top = deep * 0.82;
        solid.cuboid(self.housing, [-x, -y, 0.0], [x, y, base]);
        solid.cuboid(self.housing, [-x * 0.94, y - wall, base], [x * 0.94, y, top]);
        let ramp = [y - wall * 1.6, y - wall];
        solid.cuboid(
            self.housing,
            [-x * 0.8, ramp[0], top - deep * 0.1],
            [x * 0.8, ramp[1], top - deep * 0.02],
        );
        self.pins(solid, colour::TIN, [base, deep]);
    }

    /// DIN 41612: a male half is a shroud with a flange at each end, a female one a block with a hole for each contact.
    fn din(&self, solid: &mut Solid, female: bool) {
        let [length, thick, deep] = self.size;
        let (x, y) = (length / 2.0, thick / 2.0);
        // The flanges for the screws are 5 mm long at each end, and half as deep.
        let body = [length - 10.0, thick];
        let base = deep * 0.45;
        solid.cuboid(self.housing, [-x, -y, 0.0], [x, y, base]);
        for end in [-1.0, 1.0] {
            let at = [end * (x - 2.6), 0.0];
            solid.cylinder(colour::HOLE, at, [1.4; 2], [base, base + 0.02]);
        }
        let half = [self.contacts.pitch * 0.2, 0.5];
        if female {
            solid.pierced(
                self.housing,
                body,
                [&self.contacts.along, self.rows],
                half,
                [base, deep],
            );
            self.pins(solid, colour::GOLD, [base, base + 0.02]);
        } else {
            let hollow = [body[0] / 2.0 - 1.0, y - 1.0];
            solid.pierced(self.housing, body, [&[0.0], &[0.0]], hollow, [base, deep]);
            self.pins(solid, colour::GOLD, [base, deep * 0.9]);
        }
    }

    /// Only the strip that holds the pins.
    fn bare(&self, solid: &mut Solid) {
        let [length, thick, deep] = self.size;
        let base = self.contacts.pitch.min(deep * 0.4);
        let corner = [length / 2.0, thick / 2.0];
        solid.cuboid(
            self.housing,
            [-corner[0], -corner[1], 0.0],
            [corner[0], corner[1], base],
        );
        self.pins(solid, colour::GOLD, [base, deep]);
    }

    /// One block with a cavity around each contact, and the ramp that a plug's latch snaps over.
    fn cells(&self, solid: &mut Solid) {
        let [length, thick, deep] = self.size;
        let near = |all: &[f64], most: f64| all.windows(2).map(|p| p[1] - p[0]).fold(most, f64::min);
        let half = [
            near(&self.contacts.along, thick) * 0.4,
            near(self.rows, thick * 0.9) * 0.4,
        ];
        let floor = deep * 0.25;
        let latch = thick * 0.07;
        let size = [length, thick - latch];
        let mut block = Solid::default();
        block.cuboid(
            self.housing,
            [-length / 2.0, -size[1] / 2.0, 0.0],
            [length / 2.0, size[1] / 2.0, floor],
        );
        let rows: Vec<f64> = self.rows.iter().map(|y| y * 0.96).collect();
        block.pierced(self.housing, size, [&self.contacts.along, &rows], half, [floor, deep]);
        solid.join(block.moved([0.0, -latch / 2.0, 0.0]));
        let wide = (self.contacts.pitch * 0.45).min(length * 0.3);
        solid.cuboid(
            self.housing,
            [-wide, thick / 2.0 - latch - 0.05, deep * 0.5],
            [wide, thick / 2.0, deep * 0.72],
        );
        self.pins(solid, colour::TIN, [floor, deep * 0.8]);
    }

    fn pins(&self, solid: &mut Solid, metal: ecad_step::Colour, [from, to]: [f64; 2]) {
        let half = (self.contacts.pitch * 0.14).clamp(0.07, 0.6);
        for x in &self.contacts.along {
            for y in self.rows {
                solid.cuboid(metal, [x - half, y - half, from], [x + half, y + half, to]);
            }
        }
    }
}
