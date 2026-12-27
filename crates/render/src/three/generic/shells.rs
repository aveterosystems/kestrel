//! Sockets with a rectangular opening: modular jacks, USB, cages for modules, and card sockets.
//! Each is built with its opening up, and laid on its back when its mate comes from the side.

use super::{
    Family, Form, Generic,
    solid::{Solid, colour},
    tails::{signals, tails},
};

/// A socket. A mate from the side comes from the front, which is towards negative y.
pub(super) fn shell(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let side = generic.form != Form::Upright;
    let [deep, thick] = if side { [width, height] } else { [height, width] };
    let mut shell = Solid::default();
    match generic.family {
        Family::ModularJack => modular(generic, &mut shell, [length, thick, deep]),
        Family::DSub => d_sub(generic, &mut shell, [length, thick, deep]),
        Family::Cage => cage(generic, &mut shell, [length, thick, deep]),
        Family::CardSocket => card(generic, &mut shell, [length, thick, deep]),
        _ => usb(generic, &mut shell, [length, thick, deep]),
    }
    if side {
        // A D-Sub between the pads of both sides of a board has its middle in the middle of that.
        let middle = if generic.family == Family::DSub {
            -0.8
        } else {
            thick / 2.0
        };
        solid.tip(shell, [width / 2.0, middle]);
    } else {
        solid.join(shell);
    }
    if generic.family == Family::DSub {
        return solder_cups(generic, solid);
    }
    tails(generic, solid, [length, width], &[0.3]);
}

/// The jack of IEC 60603-7: a wide opening for the plug, a narrower one below it for its latch, and spring contacts
/// that come down from the top.
fn modular(generic: &Generic, solid: &mut Solid, [length, thick, deep]: [f64; 3]) {
    let eight = generic.name.contains("RJ45");
    let shielded = generic.terminals.iter().any(|t| t.number.starts_with('S'));
    let metal = if shielded { colour::TIN } else { generic.housing };
    let plug = [if eight { 11.7 } else { 9.7 }, 6.8_f64.min(thick * 0.6)];
    let latch = [6.2_f64.min(plug[0] * 0.65), 2.4];
    let (x, y) = (length / 2.0, thick / 2.0);
    let floor = (deep - 11.0).max(deep * 0.2);
    solid.cuboid(metal, [-x, -y, 0.0], [x, y, floor]);
    // From the bottom up: under the latch, beside it, beside the plug, and over it.
    let base = (-y + 1.6).max(y - 1.2 - plug[1] - latch[1]);
    let mut wall = |min: [f64; 2], max: [f64; 2]| {
        solid.cuboid(metal, [min[0], min[1], floor], [max[0], max[1], deep]);
    };
    // Two jacks beside each other, or more, have an opening each.
    let count = (length / 13.5).floor().max(1.0) as usize;
    let one = length / count as f64;
    wall([-x, -y], [x, base]);
    wall([-x, base + latch[1] + plug[1]], [x, y]);
    let middles: Vec<f64> = (0..count).map(|i| (i as f64 + 0.5) * one - x).collect();
    for middle in &middles {
        for (z, wide) in [
            ([base, base + latch[1]], latch[0]),
            ([base + latch[1], base + latch[1] + plug[1]], plug[0]),
        ] {
            wall([middle - one / 2.0, z[0]], [middle - wide / 2.0, z[1]]);
            wall([middle + wide / 2.0, z[0]], [middle + one / 2.0, z[1]]);
        }
    }
    let contacts = if eight { 8 } else { 6 };
    let pitch = if eight { 1.02 } else { 1.27 };
    let top = base + latch[1] + plug[1];
    for middle in middles {
        // The inside is plastic, whatever the shield.
        let half = plug[0] / 2.0;
        solid.cuboid(
            colour::BODY,
            [middle - half, base + latch[1], floor],
            [middle + half, top, floor + 0.05],
        );
        for i in 0..contacts {
            let at = middle + (f64::from(i) - f64::from(contacts - 1) / 2.0) * pitch;
            solid.cuboid(
                colour::GOLD,
                [at - 0.2, top - 1.6, floor],
                [at + 0.2, top - 1.2, deep - 2.5],
            );
        }
    }
}

/// A USB socket: a shell of sheet metal with a tongue that carries the contacts. Type B has its tongue in the middle.
fn usb(generic: &Generic, solid: &mut Solid, [length, thick, deep]: [f64; 3]) {
    let sheet = 0.35;
    let (tall, stacked) = (
        generic.name.contains("USB_B") || generic.name.contains("USB3_B"),
        thick > 13.5,
    );
    let floor = deep * 0.25;
    if tall && !stacked {
        // The housing of type B is plastic, with the metal inside.
        let open = [8.5_f64.min(length - 2.0), 7.8_f64.min(thick - 2.0)];
        solid.cuboid(
            generic.housing,
            [-length / 2.0, -thick / 2.0, 0.0],
            [length / 2.0, thick / 2.0, floor],
        );
        solid.pierced(
            generic.housing,
            [length, thick],
            [&[0.0], &[0.0]],
            open.map(|v| v / 2.0),
            [floor, deep],
        );
        solid.cuboid(colour::WHITE, [-2.8, -1.6, floor], [2.8, 1.6, deep - 1.5]);
        for x in [-1.25, 1.25] {
            for y in [-1.65, 1.6] {
                solid.cuboid(colour::GOLD, [x - 0.5, y, floor], [x + 0.5, y + 0.05, deep - 2.0]);
            }
        }
        return;
    }
    let ports: Vec<f64> = if stacked {
        vec![-thick / 4.0, thick / 4.0]
    } else {
        vec![0.0]
    };
    let one = thick / ports.len() as f64;
    let half = [length / 2.0 - sheet, one / 2.0 - sheet];
    solid.cuboid(
        colour::TIN,
        [-length / 2.0, -thick / 2.0, 0.0],
        [length / 2.0, thick / 2.0, floor],
    );
    solid.pierced(colour::TIN, [length, thick], [&[0.0], &ports], half, [floor, deep]);
    // The tongue of type A is by the top of its shell, that of the small ones by the middle.
    let large = one > 4.5;
    let plastic = if large {
        WHITE_OR_BLUE[usize::from(generic.name.contains("USB3"))]
    } else {
        colour::BODY
    };
    for port in ports {
        let y = if large { port + half[1] * 0.35 } else { port };
        let thin = (one * 0.13).max(0.3);
        let wide = half[0] * if large { 0.9 } else { 0.75 };
        solid.cuboid(plastic, [-wide, y - thin, floor], [wide, y + thin, deep - 0.8]);
        let count = if large { 4 } else { 5 };
        for i in 0..count {
            let x = (f64::from(i) - f64::from(count - 1) / 2.0) * wide * 2.0 / f64::from(count);
            let half = wide * 0.12;
            solid.cuboid(
                colour::GOLD,
                [x - half, y - thin - 0.04, floor],
                [x + half, y - thin, deep - 1.2],
            );
        }
    }
}

/// The tongue of USB 2 is white or black, that of USB 3 blue.
const WHITE_OR_BLUE: [ecad_step::Colour; 2] = [colour::WHITE, [0.1, 0.3, 0.7, 1.0]];

/// A D-Sub for the edge of a board: a flange with a hole at each end, the shell in front of it, and the insert with two
/// rows of contacts.
fn d_sub(generic: &Generic, solid: &mut Solid, [length, thick, deep]: [f64; 3]) {
    let (x, y) = (length / 2.0, thick / 2.0);
    let front = deep - 6.0;
    let mut along: Vec<f64> = signals(generic).map(|t| t.at[0]).collect();
    along.sort_by(f64::total_cmp);
    let reach = along.last().unwrap_or(&0.0) - along.first().unwrap_or(&0.0);
    let inner = [(reach / 2.0 + 2.8).min(x - 5.0), 4.2];
    solid.cuboid(
        colour::BODY,
        [-inner[0] - 1.0, -4.6, 3.5],
        [inner[0] + 1.0, 4.6, front - 1.0],
    );
    solid.cuboid(colour::TIN, [-x, -y, front - 1.0], [x, y, front]);
    for end in [-1.0, 1.0] {
        solid.cylinder(colour::HOLE, [end * (x - 3.0), 0.0], [1.6; 2], [front, front + 0.02]);
    }
    let shell = inner.map(|v| v * 2.0);
    solid.pierced(
        colour::TIN,
        shell,
        [&[0.0], &[0.0]],
        inner.map(|v| v - 0.4),
        [front, deep],
    );
    let female = generic.name.contains("SOCKET");
    let face = if female { deep - 0.4 } else { front + 0.3 };
    let hollow = inner.map(|v| v - 0.4);
    solid.cuboid(
        colour::BODY,
        [-hollow[0], -hollow[1], front],
        [hollow[0], hollow[1], face],
    );
    for (i, at) in along.iter().enumerate() {
        let y = if i % 2 == 0 { 1.42 } else { -1.42 };
        let top = if female { face + 0.02 } else { deep - 0.8 };
        let colour = if female { colour::HOLE } else { colour::GOLD };
        solid.cylinder(colour, [*at, y], [0.5; 2], [face, top]);
    }
}

/// The cups of a D-Sub on the edge of a board: its first row lies on the front, the second on the back.
fn solder_cups(generic: &Generic, solid: &mut Solid) {
    let all = signals(generic).count();
    for t in signals(generic) {
        let front = t.number.parse::<usize>().is_ok_and(|n| n <= all.div_ceil(2));
        let z = if front { [0.0, 1.2] } else { [-2.8, -1.6] };
        let [x, y] = t.at;
        solid.cuboid(
            colour::GOLD,
            [x - 0.6, y - t.half[1] * 0.8, z[0]],
            [x + 0.6, y + t.half[1] * 0.8, z[1]],
        );
        // The pin of the cup goes into the insert, 3.5 mm from the back of the part.
        solid.cuboid(
            colour::GOLD,
            [x - 0.5, generic.mm()[1] / 2.0 - 3.6, z[0] + 0.1],
            [x + 0.5, y, z[1] - 0.1],
        );
    }
}

/// A cage of sheet metal, open at its front, with the socket for the module's edge at the back.
fn cage(generic: &Generic, solid: &mut Solid, [length, thick, deep]: [f64; 3]) {
    let sheet = 0.4;
    let (x, y) = (length / 2.0, thick / 2.0);
    solid.cuboid(colour::TIN, [-x, -y, 0.0], [x, y, sheet]);
    solid.pierced(
        colour::TIN,
        [length, thick],
        [&[0.0], &[0.0]],
        [x - sheet, y - sheet],
        [sheet, deep],
    );
    solid.cuboid(
        generic.housing,
        [-x * 0.7, sheet - y, sheet],
        [x * 0.7, y * 0.3, deep * 0.25],
    );
}

/// A card socket: a plastic frame under a lid of sheet metal, with a slot at the front and the contacts in view behind
/// it.
fn card(generic: &Generic, solid: &mut Solid, [length, thick, deep]: [f64; 3]) {
    let (x, y) = (length / 2.0, thick / 2.0);
    let wall = (length * 0.05).clamp(0.5, 1.5);
    let sheet = (thick * 0.12).clamp(0.15, 0.3);
    let base = (thick * 0.25).max(0.3);
    let colour = generic.housing;
    solid.cuboid(colour, [-x, -y, 0.0], [x, base - y, deep]);
    for end in [-1.0, 1.0] {
        let (a, b) = (end * x, end * (x - wall));
        solid.cuboid(colour, [a.min(b), base - y, 0.0], [a.max(b), y - sheet, deep]);
    }
    solid.cuboid(colour, [-x, base - y, 0.0], [x, y - sheet, deep * 0.12]);
    // The lid stops short of the front, so that the edge of the card can be gripped.
    solid.cuboid(colour::TIN, [-x, y - sheet, 0.0], [x, y, deep * 0.86]);
    let mut along: Vec<f64> = signals(generic).map(|t| t.at[0]).collect();
    along.sort_by(f64::total_cmp);
    along.dedup_by(|a, b| (*a - *b).abs() < 0.3);
    for at in along.into_iter().filter(|at| at.abs() < x - wall - 0.4) {
        solid.cuboid(
            colour::GOLD,
            [at - 0.25, base - y, deep * 0.15],
            [at + 0.25, base - y + 0.12, deep * 0.93],
        );
    }
}
