//! Packages with leads along their sides or balls beneath: SOT, SOIC, SSOP and QFP with gull-wing leads, QFN and
//! DFN with terminals at their edge, and BGA. The package's x is across its rows of leads, its y along them.

use ecad_model::to_mm;

use super::{
    Generic, Terminal,
    solid::{Solid, colour},
};

/// A moulded body with gull-wing leads: out of its side, down, and out along the board.
pub(super) fn gull_wing(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let stand = 0.1;
    solid.moulded(colour::BODY, [0.0, 0.0], [width, length], [stand, height], 0.08);
    let span = generic.sizes.span.map_or(width + 1.4, to_mm);
    let thick = (height * 0.1).clamp(0.1, 0.2);
    let exit = stand + (height - stand) * 0.3;
    for terminal in generic.leads() {
        let (axis, edge) = side(terminal, [width, length]);
        // Leads on the ends of a QFP reach out as far beyond its body as those on its sides.
        let tip = if axis == 0 {
            span / 2.0
        } else {
            length / 2.0 + (span - width) / 2.0
        };
        let tip = tip.min(terminal.at[axis].abs() + terminal.half[axis]).max(edge);
        let out = terminal.at[axis].signum();
        let knee = edge + (tip - edge) * 0.35;
        let wide = lead_width(generic, terminal, axis);
        let mut part = |from: f64, to: f64, z: [f64; 2]| {
            lead(solid, terminal, axis, [out * from, out * to], wide, z);
        };
        part(edge - 0.05, knee, [exit, exit + thick]);
        part(knee - thick / 2.0, knee + thick / 2.0, [0.0, exit + thick]);
        part(knee, tip, [0.0, thick]);
    }
    generic.mark(solid, [width, length], height, mark_radius(generic));
}

/// A PLCC or SOJ: a body whose leads go down its sides and curl under it.
pub(super) fn j_leads(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let (stand, thick) = (0.6, 0.2);
    // The drawing shows the leads too, which stand out by less than their width.
    let size = [
        width - 0.5,
        length - if generic.name.contains("PLCC") { 0.5 } else { 0.0 },
    ];
    solid.moulded(colour::BODY, [0.0, 0.0], size, [stand, height], 0.2);
    let exit = stand + (height - stand) * 0.45;
    for terminal in generic.leads() {
        let (axis, edge) = side(terminal, size);
        let out = terminal.at[axis].signum();
        let wide = lead_width(generic, terminal, axis);
        let mut part = |from: f64, to: f64, z: [f64; 2]| {
            lead(solid, terminal, axis, [out * from, out * to], wide, z);
        };
        part(edge - 0.05, edge + thick, [0.0, exit]);
        let toe = terminal.at[axis].abs().min(edge) - 0.3;
        part(toe, edge + thick, [0.0, thick]);
    }
    generic.mark(solid, size, height, mark_radius(generic));
}

/// A QFN or DFN: a thin body with tinned terminals at its edge, where its pads are.
pub(super) fn no_leads(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    solid.moulded(colour::BODY, [0.0, 0.0], [width, length], [0.0, height], 0.05);
    for terminal in generic.leads() {
        let (axis, edge) = side(terminal, [width, length]);
        let out = terminal.at[axis].signum();
        let inward = (terminal.half[axis] * 2.0).clamp(0.2, 0.6);
        let wide = lead_width(generic, terminal, axis);
        lead(
            solid,
            terminal,
            axis,
            [out * (edge - inward), out * (edge + 0.01)],
            wide,
            [0.0, height.min(0.2)],
        );
    }
    generic.mark(solid, [width, length], height, mark_radius(generic));
}

/// A BGA: balls beneath a substrate, under a moulded top.
pub(super) fn balls(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let pitch = generic.sizes.pitch.map_or(0.8, to_mm);
    let radius = (pitch * 0.3).clamp(0.1, 0.4);
    for terminal in &generic.terminals {
        solid.ball(colour::TIN, [terminal.at[0], terminal.at[1], radius], radius, false);
    }
    if ["CSP", "WLP", "DSBGA"].iter().any(|n| generic.name.contains(n)) {
        // The bare chip, with no substrate.
        let size = [width, length];
        solid.cuboid(
            colour::GREY,
            [-width / 2.0, -length / 2.0, radius * 1.6],
            [width / 2.0, length / 2.0, height],
        );
        return generic.mark(solid, size, height, mark_radius(generic));
    }
    let base = radius * 1.6;
    let substrate = (height - base) * 0.3;
    solid.cuboid(
        colour::SUBSTRATE,
        [-width / 2.0, -length / 2.0, base],
        [width / 2.0, length / 2.0, base + substrate],
    );
    let top = [(width - 0.6).max(width * 0.8), (length - 0.6).max(length * 0.8)];
    solid.moulded(colour::BODY, [0.0, 0.0], top, [base + substrate, height], 0.05);
    generic.mark(solid, top, height, mark_radius(generic));
}

/// Which side of the body a lead leaves from: the axis it points along, and how far out that side is.
fn side(terminal: &Terminal, size: [f64; 2]) -> (usize, f64) {
    let beyond = |axis: usize| terminal.at[axis].abs() - size[axis] / 2.0;
    if beyond(0) >= beyond(1) {
        (0, size[0] / 2.0)
    } else {
        (1, size[1] / 2.0)
    }
}

/// A lead's width: most of its pad, and well under the pitch where pads are narrow.
fn lead_width(generic: &Generic, terminal: &Terminal, axis: usize) -> f64 {
    let pad = terminal.half[1 - axis] * 2.0;
    let pitch = generic.sizes.pitch.map(to_mm).unwrap_or(f64::MAX);
    let wide = pad * 0.75;
    if pad < pitch * 1.2 {
        wide.min(pitch * 0.55)
    } else {
        wide
    }
}

/// One straight part of a lead, from one place to another along `axis`, centred on its terminal across it.
fn lead(solid: &mut Solid, terminal: &Terminal, axis: usize, along: [f64; 2], wide: f64, z: [f64; 2]) {
    let across = terminal.at[1 - axis];
    let mut min = [0.0, 0.0, z[0]];
    let mut max = [0.0, 0.0, z[1]];
    (min[axis], max[axis]) = (along[0].min(along[1]), along[0].max(along[1]));
    (min[1 - axis], max[1 - axis]) = (across - wide / 2.0, across + wide / 2.0);
    solid.cuboid(colour::TIN, min, max);
}

fn mark_radius(generic: &Generic) -> f64 {
    generic.sizes.pitch.map_or(0.3, |p| to_mm(p) * 0.3).clamp(0.12, 0.35)
}
