//! Where each part goes, for the machine that places them.
//!
//! Both layouts follow PLACE_FILE_EXPORTER in KiCad's pcbnew/exporters/place_file_exporter.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::fmt::Write;

use ecad_model::{Board, Footprint, LayerId, Side, to_mm};

use super::{csv, natural};
use crate::gerber::time;
use crate::options::Options;
use crate::variables::fill_in;

/// The parts to place, the top side first and then by reference.
pub(crate) struct Positions {
    rows: Vec<Row>,
}

struct Row {
    reference: String,
    value: String,
    package: String,
    /// Millimetres from the origin, with y pointing up.
    at: (f64, f64),
    /// Degrees anticlockwise, as seen from the top.
    angle: f64,
    side: &'static str,
}

impl Positions {
    /// Leaves out parts that are not placed by machine and those that are not fitted.
    pub(crate) fn new(board: &Board, options: &Options) -> Self {
        let placed = |f: &&Footprint| !f.flags.not_in_positions && !f.flags.do_not_fit;
        let parts = board.footprints.iter().map(|f| &**f).filter(placed);
        let mut rows: Vec<Row> = parts.map(|f| row(f, board, options)).collect();
        rows.sort_by(|a, b| b.side.cmp(a.side).then_with(|| natural(&a.reference, &b.reference)));
        Self { rows }
    }

    pub(crate) fn csv(&self) -> String {
        let head = ["Ref", "Val", "Package", "PosX", "PosY", "Rot", "Side"].map(str::to_owned);
        let rows = self.rows.iter().map(|r| {
            let numbers = [r.at.0, r.at.1, r.angle].map(|v| format!("{v:.6}"));
            let [x, y, angle] = numbers;
            let texts = [&r.reference, &r.value, &r.package].map(String::clone);
            texts.into_iter().chain([x, y, angle, r.side.to_owned()]).collect()
        });
        csv::document(std::iter::once(head.to_vec()).chain(rows))
    }

    /// KiCad's own layout, with columns lined up by spaces.
    pub(crate) fn ascii(&self, options: &Options) -> String {
        let width = |least: usize, text: fn(&Row) -> &str| {
            let widths = self.rows.iter().map(|r| text(r).chars().count());
            widths.max().unwrap_or(0).max(least)
        };
        let (a, b, c) = (
            width(8, |r| &r.reference),
            width(8, |r| &r.value),
            width(16, |r| &r.package),
        );
        let (program, now) = (&options.program, time(options.created));
        let mut out = format!(
            "### Footprint positions - created on {now} ###\n### Printed by {} version {}\n\
             ## Unit = mm, Angle = deg.\n## Side : All\n",
            program.name, program.version
        );
        let _ = writeln!(
            out,
            "{:<a$}  {:<b$}  {:<c$}  {:>9}  {:>9}  {:>8}  Side",
            "# Ref", "Val", "Package", "PosX", "PosY", "Rot"
        );
        for r in &self.rows {
            let [name, value, package] = [&r.reference, &r.value, &r.package].map(|t| t.replace(' ', "_"));
            let _ = writeln!(
                out,
                "{name:<a$}  {value:<b$}  {package:<c$}  {:>9.4}  {:>9.4}  {:>8.4}  {}",
                r.at.0, r.at.1, r.angle, r.side
            );
        }
        out + "## End\n"
    }
}

fn row(part: &Footprint, board: &Board, options: &Options) -> Row {
    let text = |t: &str| {
        let words = fill_in(t, LayerId(0), Some(part), board);
        words.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let at = part.place.at - options.origin;
    let angle = part.place.angle.rem_euclid(360.0);
    Row {
        reference: text(part.reference()),
        value: text(part.value()),
        package: part.library.rsplit(':').next().unwrap_or("").to_owned(),
        // Adding zero takes the sign off a zero.
        at: (to_mm(at.x), -to_mm(at.y) + 0.0),
        angle: if angle > 180.0 { angle - 360.0 } else { angle },
        side: if part.side == Side::Bottom { "bottom" } else { "top" },
    }
}
