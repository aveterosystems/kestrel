//! Chip parts, power inductors, diodes and crystals: parts with a body between two ends, or pads beneath it.
//! The package's x runs from one end to the other.

use ecad_model::to_mm;

use super::{
    Family, Generic,
    cases::foot,
    solid::{Solid, colour},
};

/// A chip resistor, capacitor, inductor, fuse or LED: a body between two tinned caps.
pub(super) fn chip(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let cap = (length * 0.2).min(0.4);
    let inner = length / 2.0 - cap;
    let body = match generic.family {
        Family::ChipCapacitor => colour::CERAMIC,
        Family::ChipInductor => colour::GREY,
        Family::ChipLed | Family::ChipFuse => colour::WHITE,
        _ => colour::RESISTOR,
    };
    let lens = generic.light.filter(|_| generic.family == Family::ChipLed);
    let top = if lens.is_some() { height * 0.6 } else { height };
    solid.cuboid(body, [-inner, -width / 2.0, 0.0], [inner, width / 2.0, top]);
    if let Some(lens) = lens {
        solid.cuboid(
            lens,
            [-inner, -width / 2.0 + 0.05, top],
            [inner, width / 2.0 - 0.05, height],
        );
    }
    for side in [-1.0, 1.0] {
        let (near, far) = (side * inner, side * (length / 2.0));
        solid.cuboid(
            colour::TIN,
            [near.min(far), -width / 2.0 - 0.005, 0.0],
            [near.max(far), width / 2.0 + 0.005, height + 0.005],
        );
    }
}

/// A moulded power inductor, with its terminals beneath.
pub(super) fn power_inductor(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    solid.moulded(colour::GREY, [0.0, 0.0], [length, width], [0.0, height], 0.2);
    beside(generic, solid, [length, width], height * 0.4);
    terminals_beneath(generic, solid, [length, width], 0.3);
}

/// Feet on the pads that lie beside a body, not under it.
fn beside(generic: &Generic, solid: &mut Solid, size: [f64; 2], high: f64) {
    let out = |t: &&super::Terminal| (0..2).any(|i| t.at[i].abs() > size[i] / 2.0);
    for terminal in generic.terminals.iter().filter(out) {
        foot(terminal, solid, size, high, 0.1);
    }
}

/// A SOD diode with flat leads, or an SMA, SMB or SMC diode with leads bent under its body, as a moulded tantalum
/// capacitor has. The band marks the cathode, or the plus of a capacitor, which is pad 1.
pub(super) fn diode(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let stand = 0.05;
    solid.moulded(generic.housing, [0.0, 0.0], [length, width], [stand, height], 0.08);
    let cathode = generic.first().map_or(-1.0, |t| t.at[0].signum());
    let band = (length * 0.13).max(0.2);
    let band_x = [cathode * (length / 2.0 - 0.15), cathode * (length / 2.0 - 0.15 - band)];
    solid.cuboid(
        colour::BAND,
        [band_x[0].min(band_x[1]), -width / 2.0 + 0.1, height],
        [band_x[0].max(band_x[1]), width / 2.0 - 0.1, height + 0.02],
    );
    let span = generic.sizes.span.map_or(length + 1.0, to_mm);
    for terminal in &generic.terminals {
        let side = terminal.at[0].signum();
        let wide = (terminal.half[1] * 1.6).min(width * 0.55);
        let [y0, y1] = [terminal.at[1] - wide / 2.0, terminal.at[1] + wide / 2.0];
        if generic.family == Family::SodDiode {
            let [a, b] = [side * (length / 2.0 - 0.15), side * span / 2.0];
            solid.cuboid(colour::TIN, [a.min(b), y0, 0.0], [a.max(b), y1, 0.12]);
        } else {
            // Bent down the end of the body and back under it.
            let t = 0.15;
            let edge = side * length / 2.0;
            let [a, b] = [edge, edge + side * t];
            solid.cuboid(colour::TIN, [a.min(b), y0, 0.0], [a.max(b), y1, height * 0.55]);
            let [a, b] = [edge, edge - side * (length * 0.25)];
            solid.cuboid(colour::TIN, [a.min(b), y0, 0.0], [a.max(b), y1, t]);
        }
    }
}

/// A crystal in a ceramic base under a metal lid, with its pads beneath.
pub(super) fn crystal(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let base = (height * 0.4).min(0.45);
    solid.cuboid(
        colour::CERAMIC,
        [-length / 2.0, -width / 2.0, 0.0],
        [length / 2.0, width / 2.0, base],
    );
    let lid = [(length - 0.5).max(length * 0.8), (width - 0.5).max(width * 0.8)];
    solid.moulded(colour::TIN, [0.0, 0.0], lid, [base, height], 0.05);
    beside(generic, solid, [length, width], base);
    terminals_beneath(generic, solid, [length, width], base + 0.01);
}

/// A chip under a metal can that is its drain, soldered at its ends, with its other pads beneath.
pub(super) fn metal_lid(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    let foot = length * 0.12;
    solid.moulded(
        colour::BAND,
        [0.0, 0.0],
        [length - 2.0 * foot, width],
        [0.15, height],
        0.15,
    );
    for side in [-1.0, 1.0] {
        let (a, b) = (side * x, side * (x - foot * 1.5));
        solid.cuboid(
            colour::BAND,
            [a.min(b), -y * 0.85, 0.05],
            [a.max(b), y * 0.85, height * 0.6],
        );
    }
    terminals_beneath(generic, solid, [length, width], 0.16);
}

/// Tinned terminals under a body, where its pads are, and no further out than its edge.
fn terminals_beneath(generic: &Generic, solid: &mut Solid, size: [f64; 2], high: f64) {
    let half = [size[0] / 2.0 + 0.01, size[1] / 2.0 + 0.01];
    for terminal in &generic.terminals {
        let low = [0, 1].map(|i| (terminal.at[i] - terminal.half[i]).max(-half[i]));
        let top = [0, 1].map(|i| (terminal.at[i] + terminal.half[i]).min(half[i]));
        if low[0] < top[0] && low[1] < top[1] {
            solid.cuboid(colour::TIN, [low[0], low[1], 0.0], [top[0], top[1], high]);
        }
    }
}

/// A shunt: a strip of metal with a dark coat between its ends, which stand on the pads.
pub(super) fn shunt(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (x, y) = (length / 2.0, width / 2.0);
    let inner = x * 0.5;
    let foot = height * 0.25;
    solid.cuboid(colour::BAND, [-x, -y, foot], [x, y, height * 0.9]);
    solid.cuboid(colour::BODY, [-inner, -y, foot * 0.8], [inner, y, height]);
    for t in &generic.terminals {
        let axis = |i: usize, edge: f64| {
            let (low, high) = (t.at[i] - t.half[i] * 0.9, t.at[i] + t.half[i] * 0.9);
            [low.max(-edge), high.min(edge)]
        };
        let (a, b) = (axis(0, x), axis(1, y));
        solid.cuboid(colour::TIN, [a[0], b[0], 0.0], [a[1], b[1], foot]);
    }
}
