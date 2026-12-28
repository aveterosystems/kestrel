//! Pins that go through the board.
//!
//! Holes are by IPC-2222 and the copper round them by IPC-2221, with the figures that
//! <https://www.pcb-3d.com/tutorials/how-to-calculate-pth-hole-and-pad-diameter-sizes-according-to-ipc-7251-ipc-2222-and-ipc-2221-standards/>
//! gives for each level.

use ecad_model::{PadKind, PadShape, to_mm};

use super::{Pad, check_count, rounded};
use crate::footprint::{Density, Limits, Package, Size};

/// The least ring that KLC F7.5 lets a pad have.
const FAIR_RING: f64 = 0.15;
/// The least copper that IPC-2221 leaves round a hole once the board is made.
const RING: f64 = 0.05;

pub(super) fn pads(package: &Package, limits: &Limits, notes: &mut Vec<String>) -> Result<Vec<Pad>, String> {
    let (columns, rows) = (check_count(package.columns)?, check_count(package.rows)?);
    let (pitch_x, pitch_y) = (package.column_pitch()?, package.pitch()?);
    if package.around && columns != 2 {
        return Err("Only two rows of pins can be numbered down one and up the other.".into());
    }
    let (hole, size) = sizes(package, limits, [columns, rows], [pitch_x, pitch_y], notes)?;
    let mut pads = vec![];
    for place in 0..columns * rows {
        let (column, row) = match (package.around, place / rows) {
            (true, 0) => (0, place),
            (true, _) => (1, 2 * rows - 1 - place),
            (false, _) => (place % columns, place / columns),
        };
        if package.is_missing(&(place + 1).to_string()) {
            continue;
        }
        let along = |n: u32, count: u32, pitch: f64| (f64::from(n) - f64::from(count - 1) / 2.) * pitch;
        let shape = match (pads.is_empty(), size[0] == size[1]) {
            // KLC F7.3: pad 1 is told by its shape.
            (true, _) => rounded(size),
            (_, true) => PadShape::Circle,
            _ => PadShape::Oval,
        };
        pads.push(Pad {
            kind: PadKind::Through,
            shape,
            hole: Some([hole; 2]),
            ..Pad::flat(
                (pads.len() + 1).to_string(),
                [along(column, columns, pitch_x), along(row, rows, pitch_y)],
                size,
            )
        });
    }
    Ok(pads)
}

/// The hole, and the pad round it.
fn sizes(
    package: &Package,
    limits: &Limits,
    counts: [u32; 2],
    pitches: [f64; 2],
    notes: &mut Vec<String>,
) -> Result<(f64, [f64; 2]), String> {
    let (hole, size) = match &package.land {
        Some(land) => {
            notes.push("Pads and holes as the land pattern gives them.".into());
            let hole = package.leads(&package.lead_width, "The diameter of the holes")?[0];
            (hole.usual_mm(), [land.width.usual_mm(); 2])
        }
        None => {
            let [pin, _] = package.leads(&package.lead_width, "The diameter of the pins")?;
            let room = [0, 1].map(|axis| match counts[axis] {
                1 => f64::MAX,
                _ => ((pitches[axis] - to_mm(limits.clearance)) * 20. + 1e-6).floor() / 20.,
            });
            let usual = for_pin(pin, package.density, limits, room, notes);
            match ring(usual) < FAIR_RING - 1e-6 && package.density != Density::Least {
                // A tighter hole leaves more copper where pins are close together.
                true => {
                    notes.clear();
                    for_pin(pin, Density::Least, limits, room, notes)
                }
                false => usual,
            }
        }
    };
    let (ring, least) = (ring((hole, size)), to_mm(limits.ring));
    if ring < least - 1e-6 {
        return Err(format!(
            "A hole of {hole:.2} mm leaves {ring:.2} mm of copper round it, and the board needs {least}. Check the pitch and the pins."
        ));
    }
    Ok((hole, size))
}

/// By the figures of one level. Pads give way where pins are close together.
fn for_pin(pin: Size, density: Density, limits: &Limits, room: [f64; 2], notes: &mut Vec<String>) -> (f64, [f64; 2]) {
    let step = |length: f64| (length * 20. - 1e-6).ceil() / 20.;
    let (play, made) = match density {
        Density::Most => (0.25, 0.6),
        Density::Nominal => (0.2, 0.5),
        Density::Least => (0.15, 0.4),
    };
    let hole = step(to_mm(pin.most) + play).max(to_mm(limits.hole));
    let pad = step(hole + 2. * RING + made);
    let size = room.map(|room| pad.min(room));
    notes.push(format!(
        "Holes {play} mm wider than the pins by IPC-2222, pads by IPC-2221, level {}.",
        density.level()
    ));
    if size != [pad; 2] {
        notes.push(format!("Pads narrower than {pad} mm, as the pins are close together."));
    }
    (hole, size)
}

/// The copper round the hole, where there is least of it.
fn ring((hole, size): (f64, [f64; 2])) -> f64 {
    (size[0].min(size[1]) - hole) / 2.
}
