//! Parts in a plain moulded case: relays, power modules, encapsulated transformers and buzzers.

use super::{
    Family, Form, Generic, Terminal,
    solid::{Solid, colour},
    through_hole::PIN_BELOW,
};

/// How far a case stands off the board, on small feet or on its leads.
const STAND: f64 = 0.3;

/// A relay: a case over a base, with a seam between and a dot at pin 1.
pub(super) fn relay(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    legs(generic, solid, [length, width], STAND);
    let seam = STAND + (height * 0.08).max(0.4);
    solid.cuboid(
        colour::GREY,
        [-length / 2.0, -width / 2.0, STAND],
        [length / 2.0, width / 2.0, seam],
    );
    // The print of the dot is part of the greatest height.
    let top = height - 0.02;
    let size = [length - 0.3, width - 0.3];
    solid.moulded(colour::BODY, [0.0, 0.0], size, [seam, top], (width * 0.04).min(0.5));
    generic.mark(solid, size, top, dot(size));
}

/// A potted block: a power module, with its label, or an encapsulated transformer.
pub(super) fn block(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let size = [length, width];
    legs(generic, solid, size, STAND.min(height * 0.1));
    let drawn = generic.drawing.loops.first().filter(|ring| ring.len() > 5);
    match drawn {
        // One with steps in its outline has straight sides.
        Some(outline) => solid.prism(generic.housing, outline, [STAND.min(height * 0.1), height]),
        None if generic.form == Form::Round => {
            solid.cylinder(
                generic.housing,
                [0.0, 0.0],
                [length / 2.0; 2],
                [STAND.min(height * 0.1), height],
            );
        }
        None => solid.moulded(
            generic.housing,
            [0.0, 0.0],
            size,
            [STAND.min(height * 0.1), height],
            (width * 0.03).clamp(0.05, 0.6),
        ),
    }
    if generic.form != Form::Round {
        generic.mark(solid, size, height, dot(size));
    }
    if generic.family == Family::PowerModule && width > 5.0 {
        let half = [length * 0.3, width * 0.22];
        solid.cuboid(
            colour::GREY,
            [-half[0], -half[1], height],
            [half[0], half[1], height + 0.02],
        );
    }
}

/// A socket for a relay: a block or a round one, with a slot over each of its contacts.
pub(super) fn relay_socket(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let size = [length, width];
    legs(generic, solid, size, STAND);
    if generic.form == Form::Round {
        solid.cylinder(generic.housing, [0.0, 0.0], [length / 2.0; 2], [STAND, height]);
        // The hole for the key of the relay's plug.
        solid.cylinder(colour::HOLE, [0.0, 0.0], [length * 0.13; 2], [height, height + 0.02]);
    } else {
        solid.moulded(generic.housing, [0.0, 0.0], size, [STAND, height], 0.4);
    }
    for t in &generic.terminals {
        let [x, y] = t.at.map(|v| v * 0.92);
        solid.cuboid(
            colour::HOLE,
            [x - 0.5, y - 1.3, height],
            [x + 0.5, y + 1.3, height + 0.02],
        );
    }
}

/// The end of a flat cable, soldered to its pads.
pub(super) fn flat(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let [x, y] = [length / 2.0, width / 2.0];
    let whole = [[-x, -y], [x, -y], [x, y], [-x, y]];
    let outline = generic.drawing.loops.first().map_or(&whole[..], |ring| ring);
    solid.prism(colour::TAPE, outline, [0.05, height]);
    for t in &generic.terminals {
        let ([x, y], [a, b]) = (t.at, t.half.map(|v| v * 0.8));
        solid.cuboid(colour::TIN, [x - a, y - b, 0.0], [x + a, y + b, height + 0.01]);
    }
}

/// A buzzer: a round or a square case with its sound hole in the middle, and a plus at pin 1.
pub(super) fn buzzer(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let radius = length.min(width) / 2.0;
    let size = [length, width];
    legs(generic, solid, size, STAND);
    if generic.form == Form::Round {
        let edge = (height * 0.08).min(0.6);
        solid.cylinder(colour::BODY, [0.0, 0.0], [radius, radius], [STAND, height - edge]);
        solid.cylinder(
            colour::BODY,
            [0.0, 0.0],
            [radius, radius - edge],
            [height - edge, height],
        );
    } else {
        solid.moulded(colour::BODY, [0.0, 0.0], size, [STAND, height], 0.2);
    }
    solid.cylinder(
        colour::MARK,
        [0.0, 0.0],
        [radius * 0.3, radius * 0.3],
        [height, height + 0.02],
    );
    solid.cylinder(
        colour::HOLE,
        [0.0, 0.0],
        [radius * 0.2, radius * 0.2],
        [height, height + 0.04],
    );
    if let Some(first) = generic.first() {
        let far = first.at[0].hypot(first.at[1]).max(0.1);
        let [x, y] = first.at.map(|v| v / far * radius * 0.65);
        let (long, thin) = (radius * 0.14, radius * 0.03);
        for [a, b] in [[long, thin], [thin, long]] {
            let top = height + 0.02;
            solid.cuboid(colour::BAND, [x - a, y - b, height], [x + a, y + b, top]);
        }
    }
}

/// A latch for the end of a small card: a bar across the board with an arm at each side, open to the front.
pub(super) fn card_latch(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    legs(generic, solid, [length, width], 0.1);
    solid.cuboid(generic.housing, [-x, y * 0.2, 0.1], [x, y * 0.8, height * 0.7]);
    for side in [-1.0, 1.0] {
        let (outer, inner) = (side * x, side * x * 0.67);
        solid.cuboid(
            generic.housing,
            [outer.min(inner), -y, 0.1],
            [outer.max(inner), y * 0.8, height],
        );
    }
}

/// What holds a body of `size` to the board: a pin through each hole up to `stand`, or a foot that comes down the
/// body's side and reaches out over its pad.
pub(super) fn legs(generic: &Generic, solid: &mut Solid, size: [f64; 2], stand: f64) {
    for terminal in &generic.terminals {
        if terminal.hole {
            let radius = pin_radius(terminal);
            solid.cylinder(colour::TIN, terminal.at, [radius, radius], [-PIN_BELOW, stand]);
        } else {
            foot(terminal, solid, size, generic.mm()[2] * 0.4, stand);
        }
    }
}

/// The radius of a pin that fits the hole of a pad.
pub(super) fn pin_radius(terminal: &Terminal) -> f64 {
    (terminal.half[0].min(terminal.half[1]) * 0.45).clamp(0.15, 0.6)
}

/// A foot over one pad for surface mounting, from `high` on the body's side.
pub(super) fn foot(terminal: &Terminal, solid: &mut Solid, size: [f64; 2], high: f64, stand: f64) {
    let beyond = |axis: usize| terminal.at[axis].abs() + terminal.half[axis] - size[axis] / 2.0;
    let axis = usize::from(beyond(1) > beyond(0));
    let (edge, out) = (size[axis] / 2.0, terminal.at[axis].signum());
    let tip = terminal.at[axis].abs() + terminal.half[axis] * 0.7;
    let wide = terminal.half[1 - axis] * 0.7;
    let mut part = |from: f64, to: f64, z: [f64; 2]| {
        let [mut min, mut max] = [[0.0, 0.0, z[0]], [0.0, 0.0, z[1]]];
        (min[axis], max[axis]) = ((out * from).min(out * to), (out * from).max(out * to));
        min[1 - axis] = terminal.at[1 - axis] - wide;
        max[1 - axis] = terminal.at[1 - axis] + wide;
        solid.cuboid(colour::TIN, min, max);
    };
    if tip <= edge + 0.2 {
        let inner = terminal.at[axis].abs() - terminal.half[axis] * 0.7;
        part(inner, tip, [0.0, stand + 0.05]);
    } else {
        part(edge - 0.3, tip, [0.0, 0.2]);
        part(edge - 0.1, edge + 0.15, [0.0, high.max(stand + 0.1)]);
    }
}

/// The radius of a pin 1 dot on a case of `size`.
fn dot(size: [f64; 2]) -> f64 {
    (size[0].min(size[1]) * 0.06).clamp(0.2, 0.7)
}
