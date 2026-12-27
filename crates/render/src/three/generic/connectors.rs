//! Pin headers, sockets and USB-C sockets.

use super::{
    Family, Generic, Source,
    solid::{Solid, colour},
};

/// How far pins reach below the board's top, as in Samtec's TSW series.
const PIN_BELOW: f64 = 3.0;
/// How far a header's pins stand above its plastic.
const PIN_ABOVE: f64 = 6.0;

/// A pin header or a socket: one block of plastic over all its pads, with gold pins.
pub(super) fn header(generic: &Generic, solid: &mut Solid) {
    let [_, _, height] = generic.mm();
    let pitch = 2.54;
    let first = generic.terminals.first().map_or([0.0; 2], |t| t.at);
    let (min, max) = generic.terminals.iter().fold((first, first), |(min, max), t| {
        (
            [min[0].min(t.at[0]), min[1].min(t.at[1])],
            [max[0].max(t.at[0]), max[1].max(t.at[1])],
        )
    });
    let edge = pitch / 2.0;
    solid.cuboid(
        colour::BODY,
        [min[0] - edge, min[1] - edge, 0.0],
        [max[0] + edge, max[1] + edge, height],
    );
    let socket = generic.family == Family::Socket;
    let top = if socket { 0.5 } else { height + PIN_ABOVE };
    for t in &generic.terminals {
        let [x, y] = t.at;
        solid.cuboid(
            colour::GOLD,
            [x - 0.32, y - 0.32, -PIN_BELOW],
            [x + 0.32, y + 0.32, top],
        );
        if socket {
            solid.cuboid(
                colour::HOLE,
                [x - 0.5, y - 0.5, height],
                [x + 0.5, y + 0.5, height + 0.02],
            );
        }
    }
}

/// A USB-C socket: a rounded metal shell, its mouth facing away from the row of pads for its contacts.
pub(super) fn usb_c(generic: &Generic, solid: &mut Solid) {
    let [depth, width, height] = generic.mm();
    let surface: Vec<_> = generic.terminals.iter().filter(|t| !t.hole).collect();
    let holes: Vec<_> = generic.terminals.iter().filter(|t| t.hole).collect();
    let mean = |all: &[&super::Terminal]| all.iter().map(|t| t.at[1]).sum::<f64>() / all.len().max(1) as f64;
    let row = if surface.is_empty() { 0.0 } else { mean(&surface) };
    let mouth = if holes.is_empty() {
        -row.signum()
    } else {
        (mean(&holes) - row).signum()
    };
    let mouth = if mouth == 0.0 { -1.0 } else { mouth };
    // The drawing shows where the body is; without one it starts at its contacts.
    let drawn = matches!(generic.source, Source::Outline(_));
    let back = if drawn { -mouth * depth / 2.0 } else { row + mouth * 0.7 };
    let front = back + mouth * depth;
    // A flange or tabs beside the shell are drawn too.
    let width = width.min(8.94);
    stadium(
        solid,
        colour::TIN,
        [back.min(front), back.max(front)],
        [width, height],
        0.0,
    );
    let face = [front - mouth * 0.01, front + mouth * 0.01];
    stadium(
        solid,
        colour::HOLE,
        [face[0].min(face[1]), face[0].max(face[1])],
        [width - 0.74, height - 0.76],
        0.38,
    );
    for t in surface {
        let wide = t.half[0] * 1.4;
        let half = t.half[1] * 0.5;
        solid.cuboid(
            colour::TIN,
            [t.at[0] - wide / 2.0, t.at[1] - half, 0.0],
            [t.at[0] + wide / 2.0, t.at[1] + half, 0.1],
        );
        let near = t.at[1] - mouth * half;
        solid.cuboid(
            colour::TIN,
            [t.at[0] - wide / 2.0, near.min(back), 0.0],
            [t.at[0] + wide / 2.0, near.max(back), 0.1],
        );
    }
    for t in holes {
        let [x, y] = t.at;
        let half = [t.half[0] * 0.6, t.half[1] * 0.6];
        solid.cuboid(
            colour::TIN,
            [x - half[0], y - half[1], -1.5],
            [x + half[0], y + half[1], 0.5],
        );
    }
}

/// A shape with round ends across x, `size` wide and high, running along y between `along`, from `z` up.
fn stadium(solid: &mut Solid, colour: ecad_step::Colour, along: [f64; 2], size: [f64; 2], z: f64) {
    let radius = size[1] / 2.0;
    let steps = 8;
    let rings: Vec<_> = (0..=steps)
        .map(|i| {
            let angle = std::f64::consts::PI * i as f64 / steps as f64;
            let half = size[0] / 2.0 - radius + radius * angle.sin();
            let middle = (along[0] + along[1]) / 2.0;
            (
                z + radius - radius * angle.cos(),
                super::solid::rectangle([0.0, middle], [2.0 * half, along[1] - along[0]]),
            )
        })
        .collect();
    solid.loft(colour, &rings, false);
}
