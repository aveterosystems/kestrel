//! Long connectors that open upwards: socket strips with a hole for each pin, sockets with a slot for the edge of a
//! card, and the two halves that join one board to another.

use super::{
    Form, Generic,
    solid::{Solid, colour},
    tails::{Contacts, tails},
};

/// A block with a square hole over each contact, for pins.
pub(super) fn socket_strip(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let contacts = Contacts::new(generic);
    let rows = rows(&contacts, width);
    let floor = height * 0.4;
    let half = [
        contacts.pitch * 0.22,
        contacts.pitch.min(width / rows.len() as f64) * 0.22,
    ];
    let (x, y) = (length / 2.0, width / 2.0);
    solid.cuboid(generic.housing, [-x, -y, STAND], [x, y, floor]);
    solid.pierced(
        generic.housing,
        [length, width],
        [&contacts.along, &rows],
        half,
        [floor, height],
    );
    for x in &contacts.along {
        for y in &rows {
            let [a, b] = half;
            let spring = [y - b, y - b * 0.5];
            solid.cuboid(
                colour::GOLD,
                [x - a * 0.6, spring[0], floor],
                [x + a * 0.6, spring[1], height * 0.95],
            );
        }
    }
    tails(generic, solid, [length, width], &[STAND + 0.1]);
}

/// A block with one slot for the edge of a card, contacts on both sides of it, and a rib where contacts are left out.
/// A card that lies comes from the front.
pub(super) fn edge_socket(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let side = generic.form != Form::Upright;
    let [deep, thick] = if side { [width, height] } else { [height, width] };
    let contacts = Contacts::new(generic);
    let slot = [reach(&contacts) + contacts.pitch * 1.6, SLOT.min(thick * 0.45)];
    let slot = [slot[0].min(length * 0.96), slot[1]];
    let floor = deep * 0.25;
    let mut block = Solid::default();
    trough(
        generic,
        &mut block,
        [length, thick],
        slot,
        [if side { 0.0 } else { STAND }, floor, deep],
    );
    let y = slot[1] / 2.0;
    let half = contacts.pitch * 0.25;
    for x in &contacts.along {
        for side in [-1.0, 1.0] {
            let (a, b) = (side * y, side * (y - 0.2));
            block.cuboid(
                colour::GOLD,
                [x - half, a.min(b), floor],
                [x + half, a.max(b), deep * 0.92],
            );
        }
    }
    let gaps = contacts.along.windows(2).filter(|p| p[1] - p[0] > contacts.pitch * 1.6);
    for gap in gaps {
        let x = (gap[0] + gap[1]) / 2.0;
        block.cuboid(generic.housing, [x - 0.4, -y, floor], [x + 0.4, y, deep * 0.95]);
    }
    if side {
        solid.tip(block, [width / 2.0, thick / 2.0 + STAND]);
    } else {
        solid.join(block);
    }
    tails(generic, solid, [length, width], &[STAND + 0.1]);
}

/// A low block whose springs stand out of its top, to press on the pads of a board above it.
pub(super) fn spring_contacts(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let contacts = Contacts::new(generic);
    let top = height * 0.85;
    solid.moulded(generic.housing, [0.0, 0.0], [length, width], [STAND, top], 0.15);
    let half = contacts.pitch * 0.2;
    for x in &contacts.along {
        for y in [-width * 0.2, width * 0.2] {
            solid.cuboid(colour::GOLD, [x - half, y - 0.8, top], [x + half, y + 0.8, top + 0.03]);
            solid.cuboid(colour::GOLD, [x - half, y - 0.3, top], [x + half, y + 0.3, height]);
        }
    }
    tails(generic, solid, [length, width], &[STAND + 0.1]);
}

/// One half of a connector between two boards: the receptacle, whose contacts stand on both sides of an island in a
/// shroud, or the plug, whose contacts are on the outside of what goes in there.
pub(super) fn board_to_board(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let contacts = Contacts::new(generic);
    let half = contacts.pitch * 0.25;
    let floor = height * 0.35;
    let wall = width * 0.14;
    if is_plug(&generic.name) {
        let inner = [length - 4.0 * wall, width * 0.6];
        let (x, y) = (length / 2.0, width / 2.0);
        solid.cuboid(generic.housing, [-x, -y, STAND], [x, y, floor]);
        trough(
            generic,
            solid,
            inner,
            [inner[0] - 2.0 * wall, inner[1] - 2.0 * wall],
            [floor, floor, height],
        );
        let y = inner[1] / 2.0;
        for x in &contacts.along {
            for side in [-1.0, 1.0] {
                let (a, b) = (side * (y - wall), side * (y + 0.05));
                solid.cuboid(
                    colour::GOLD,
                    [x - half, a.min(b), floor],
                    [x + half, a.max(b), height + 0.01],
                );
            }
        }
    } else {
        let opening = [length - 3.0 * wall, width - 2.0 * wall];
        trough(generic, solid, [length, width], opening, [STAND, floor, height]);
        let (x, y) = (reach(&contacts) / 2.0 + contacts.pitch, width * 0.15);
        solid.cuboid(generic.housing, [-x, -y, floor], [x, y, height * 0.85]);
        for x in &contacts.along {
            for side in [-1.0, 1.0] {
                let (a, b) = (side * y, side * (y + 0.12));
                solid.cuboid(
                    colour::GOLD,
                    [x - half, a.min(b), floor],
                    [x + half, a.max(b), height * 0.8],
                );
            }
        }
    }
    tails(generic, solid, [length, width], &[STAND + 0.1]);
}

/// How far a block stands off the board.
const STAND: f64 = 0.1;
/// A slot for a card 1.6 mm thick, with its contacts.
const SLOT: f64 = 2.2;

/// Whether a name is that of the half that goes into the other: `DF40C-24DP`, `FX8-120P`, `P050VA1`, `Terminal`.
fn is_plug(name: &str) -> bool {
    let words = || name.split(['_', '-', '.']);
    let counted = |w: &str| {
        let kind = w.trim_start_matches(|c: char| c.is_ascii_digit());
        kind.len() < w.len() && matches!(kind, "P" | "DP")
    };
    let wp7b = |w: &str| w.starts_with("P0") && w.ends_with("VA1");
    words().any(|w| counted(w) || wp7b(w) || matches!(w, "TERMINAL" | "PLUG" | "HEADER"))
}

/// Where rows of holes are across a block.
fn rows(contacts: &Contacts, width: f64) -> Vec<f64> {
    let count = contacts.rows.len();
    if count > 2 || contacts.rows.iter().all(|y| y.abs() < width * 0.35) {
        return contacts.rows.clone();
    }
    let apart = contacts.pitch.min(width * 0.5).max(width * 0.3);
    (0..count)
        .map(|i| (i as f64 - (count as f64 - 1.0) / 2.0) * apart)
        .collect()
}

/// From the first contact to the last.
fn reach(contacts: &Contacts) -> f64 {
    contacts.along.last().unwrap_or(&0.0) - contacts.along.first().unwrap_or(&0.0)
}

/// A block of `size` with an opening in its top, from `low` up to the floor of that, and up to its rim.
pub(super) fn trough(
    generic: &Generic,
    solid: &mut Solid,
    size: [f64; 2],
    opening: [f64; 2],
    [low, floor, top]: [f64; 3],
) {
    let [x, y] = size.map(|v| v / 2.0);
    let colour = generic.housing;
    if floor > low {
        solid.cuboid(colour, [-x, -y, low], [x, y, floor]);
    }
    solid.pierced(colour, size, [&[0.0], &[0.0]], opening.map(|v| v / 2.0), [floor, top]);
}
