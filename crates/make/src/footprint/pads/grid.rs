//! Balls and lands in rows and columns under the body.
//!
//! How a pad goes by its ball is ported from KiCad's footprint generator, `ipc_ball_get_pad_size` in
//! `src/generators/tools/footprint/ipc_pad_size_calculators.py`. Copyright The KiCad Librarian Team. GPL-3.0-or-later.

use ecad_model::PadShape;

use super::{Pad, check_count};
use crate::footprint::{Density, Package, Style};

/// The letters of rows by JEDEC, without those that look like others.
const LETTERS: &[u8] = b"ABCDEFGHJKLMNPRTUVWY";

pub(super) fn pads(package: &Package, notes: &mut Vec<String>) -> Result<Vec<Pad>, String> {
    let (columns, rows) = (check_count(package.columns)?, check_count(package.rows)?);
    let (pitch_x, pitch_y) = (package.column_pitch()?, package.pitch()?);
    let size = size(package, notes)?;
    let mut pads = vec![];
    for row in 0..rows {
        for column in 0..columns {
            let number = format!("{}{}", row_letters(row), column + 1);
            if package.is_missing(&number) {
                continue;
            }
            let along = |n: u32, count: u32, pitch: f64| (f64::from(n) - f64::from(count - 1) / 2.) * pitch;
            pads.push(Pad {
                shape: PadShape::Circle,
                ..Pad::flat(
                    number,
                    [along(column, columns, pitch_x), along(row, rows, pitch_y)],
                    [size; 2],
                )
            });
        }
    }
    Ok(pads)
}

/// The diameter of the pads: that of the balls with what IPC-7352 table 3-11 takes off, or puts on for lands, which
/// don't melt.
fn size(package: &Package, notes: &mut Vec<String>) -> Result<f64, String> {
    if let Some(land) = &package.land {
        notes.push("Pads as the land pattern gives them.".into());
        return Ok(land.width.usual_mm());
    }
    let [ball, _] = package.leads(&package.lead_width, "The diameter of the balls or lands")?;
    let share = match (package.style, package.density) {
        (Style::Balls, Density::Most) => -0.15,
        (Style::Balls, Density::Nominal) => -0.20,
        (Style::Balls, Density::Least) => -0.25,
        (_, Density::Most) => 0.15,
        (_, Density::Nominal) => 0.10,
        (_, Density::Least) => 0.05,
    };
    notes.push(format!(
        "Pads {:.0} % {} than the {} by IPC-7352 table 3-11, level {}.",
        f64::abs(share) * 100.,
        if share < 0. { "smaller" } else { "larger" },
        if share < 0. { "balls" } else { "lands" },
        package.density.level()
    ));
    Ok(((1. + share) * ball.usual_mm() * 100.).round_ties_even() / 100.)
}

/// A, B, C and on, then AA, AB and on.
pub(in crate::footprint) fn row_letters(row: u32) -> String {
    let base = LETTERS.len() as u32;
    let letter = |n: u32| char::from(LETTERS[(n % base) as usize]);
    match row / base {
        0 => letter(row).into(),
        more => format!("{}{}", letter(more - 1), letter(row)),
    }
}
