//! The pad under the body that takes the heat away, with its paste in several openings and its thermal vias.

use ecad_model::{PadKind, PadShape, to_mm};

use super::{
    Exposed, Limits, Package,
    pads::{Pad, Stack, rounded},
};

/// How much of the pad gets paste. A part would float on more. KiCad's footprint generator takes the same share, and
/// so do 437 of the 442 packages in it that say so.
const PASTE: f64 = 0.65;
/// How much of the pad one opening is for, in millimetres. Half of those packages with two openings along a side are
/// under 2.4 mm there, with three under 4.0 and with four under 5.2.
const OPENING: f64 = 1.35;
/// The hole of a thermal via where nothing else is asked for.
const HOLE: f64 = 0.3;
/// The copper round it.
const RING: f64 = 0.1;

pub(super) fn pads(
    exposed: &Exposed,
    package: &Package,
    limits: &Limits,
    others: &[Pad],
    notes: &mut Vec<String>,
) -> Result<Vec<Pad>, String> {
    if package.style.has_two_ends() || package.style.has_grid() {
        return Err("Only packages with leads along their edges, or a land pattern, can have an exposed pad.".into());
    }
    let size = exposed.size.map(|size| size.usual_mm());
    if size.iter().any(|side| *side < 0.1) || exposed.at.iter().any(|at| !at.is_finite()) {
        return Err("The size of the exposed pad is missing.".into());
    }
    let number = number(others);
    let mut pads = vec![Pad {
        shape: PadShape::Rect,
        stack: Stack::NoPaste,
        is_heatsink: true,
        ..Pad::flat(number.clone(), exposed.at, size)
    }];
    pads.extend(paste(exposed, size));
    if exposed.vias.iter().all(|count| *count > 0) {
        pads.extend(vias(exposed, size, limits, &number, notes)?);
    }
    Ok(pads)
}

/// The number after the last, as datasheets have it.
fn number(others: &[Pad]) -> String {
    let highest = others.iter().filter_map(|pad| pad.number.parse::<u32>().ok()).max();
    (highest.unwrap_or(others.len() as u32) + 1).to_string()
}

/// Points in rows and columns round the middle, `apart` from each other.
fn grid(counts: [u32; 2], apart: [f64; 2], at: [f64; 2]) -> impl Iterator<Item = [f64; 2]> {
    let along = move |axis: usize, n: u32| at[axis] + (f64::from(n) - f64::from(counts[axis] - 1) / 2.) * apart[axis];
    (0..counts[1]).flat_map(move |row| (0..counts[0]).map(move |column| [along(0, column), along(1, row)]))
}

/// The openings for paste, each in the middle of its share of the pad.
fn paste(exposed: &Exposed, size: [f64; 2]) -> impl Iterator<Item = Pad> {
    let counts = size.map(|side| ((side / OPENING).round() as u32).clamp(1, 20));
    let shares = [0, 1].map(|axis| size[axis] / f64::from(counts[axis]));
    let opening = shares.map(|side| side * PASTE.sqrt());
    grid(counts, shares, exposed.at).map(move |at| Pad {
        shape: rounded(opening),
        stack: Stack::Paste,
        ..Pad::flat("", at, opening)
    })
}

/// Thermal vias, and the copper on the other side that they lead to.
fn vias(
    exposed: &Exposed,
    size: [f64; 2],
    limits: &Limits,
    number: &str,
    notes: &mut Vec<String>,
) -> Result<Vec<Pad>, String> {
    let asked = exposed.hole.map_or(HOLE, |hole| hole.usual_mm());
    let hole = asked.max(to_mm(limits.hole));
    if hole > asked {
        notes.push(format!(
            "Thermal vias of {hole} mm, as the board can't have {asked} mm."
        ));
    }
    let across = hole + 2. * RING.max(to_mm(limits.ring));
    let counts = exposed.vias.map(|count| count.min(20));
    // As far apart as the pad lets them be, up to twice their width at the edge.
    let apart = [0, 1].map(|axis| (size[axis] - across) / f64::from(counts[axis].max(2) - 1));
    let apart = [0, 1].map(|axis| apart[axis].min(size[axis] / f64::from(counts[axis])));
    let least = hole + to_mm(limits.clearance);
    if (0..2).any(|axis| (counts[axis] > 1 && apart[axis] < least) || size[axis] < across) {
        return Err(format!(
            "{} by {} thermal vias of {hole} mm don't fit on the exposed pad.",
            counts[0], counts[1]
        ));
    }
    let mut pads: Vec<Pad> = grid(counts, apart, exposed.at)
        .map(|at| Pad {
            kind: PadKind::Through,
            shape: PadShape::Circle,
            hole: Some([hole; 2]),
            stack: Stack::Via,
            is_via: true,
            is_heatsink: true,
            ..Pad::flat(number, at, [across; 2])
        })
        .collect();
    pads.push(Pad {
        shape: PadShape::Rect,
        stack: Stack::Bottom,
        is_heatsink: true,
        ..Pad::flat(number, exposed.at, size)
    });
    Ok(pads)
}
