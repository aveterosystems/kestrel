//! Rows written out so that what is below each other in a table stays so. Which of three columns a lone figure is in
//! says whether it is a minimum, a typical value or a maximum.

use super::{Line, rows::Row};

/// The most blanks between two columns.
const GAP: usize = 3;
/// No line is laid out wider than this many letters, however small they are.
const MOST_COLUMNS: f64 = 500.0;
/// A gap between rows that ends a table or a paragraph, in heights of a letter.
const APART: f64 = 2.2;

/// Writes rows to the end of `to`.
pub(super) fn write(rows: &[Row], to: &mut Vec<Line>) {
    let mut start = 0;
    for next in 1..=rows.len() {
        let ends = rows.get(next).is_none_or(|row| {
            let before = &rows[next - 1];
            row.base() - before.base() > APART * row.size().max(before.size())
        });
        if ends {
            if to.last().is_some_and(|line| !line.text.is_empty()) {
                to.push(Line::empty());
            }
            write_block(&rows[start..next], to);
            start = next;
        }
    }
}

/// Writes rows that follow each other. Lines of running text in between would keep the columns apart, so what is before
/// and after such a line is laid out by itself.
fn write_block(rows: &[Row], to: &mut Vec<Line>) {
    let width = width(rows);
    let is_text = |row: &Row| match row.pieces.as_slice() {
        [only] => only.right - only.left > 0.6 * width,
        _ => false,
    };
    for part in rows.chunk_by(|a, b| is_text(a) == is_text(b)) {
        if part.iter().all(|row| row.pieces.len() == 1) {
            to.extend(part.iter().map(|row| Line {
                text: row.pieces[0].text.clone(),
                size: row.size(),
            }));
        } else {
            write_table(part, to);
        }
    }
}

fn width(rows: &[Row]) -> f64 {
    let all = || rows.iter().flat_map(|row| &row.pieces);
    let left = all().map(|piece| piece.left).fold(f64::INFINITY, f64::min);
    all().map(|piece| piece.right).fold(left, f64::max) - left
}

fn write_table(rows: &[Row], to: &mut Vec<Line>) {
    let all = || rows.iter().flat_map(|row| &row.pieces);
    let left = all().map(|piece| piece.left).fold(f64::INFINITY, f64::min);
    // As wide as the narrowest text needs, so that nothing is pushed out of its column.
    let letters = |text: &str| text.chars().count();
    let widths = all()
        .filter(|piece| letters(&piece.text) >= 3)
        .map(|piece| (piece.right - piece.left) / letters(&piece.text) as f64);
    let smallest = all().map(|piece| piece.size).fold(f64::INFINITY, f64::min);
    let narrow = widths
        .fold(f64::INFINITY, f64::min)
        .clamp(0.25 * smallest, 0.6 * smallest);
    let letter = narrow.max(width(rows) / MOST_COLUMNS);

    let mut lines: Vec<Vec<char>> = Vec::new();
    for row in rows {
        let mut line: Vec<char> = Vec::new();
        for piece in &row.pieces {
            let place = ((piece.left - left) / letter).round() as usize;
            let after = if line.is_empty() { 0 } else { line.len() + 2 };
            line.resize(place.max(after), ' ');
            line.extend(piece.text.chars());
        }
        lines.push(line);
    }
    let kept = kept_columns(&lines);
    for (row, line) in rows.iter().zip(lines) {
        let text: String = line
            .iter()
            .zip(&kept)
            .filter(|(_, kept)| **kept)
            .map(|(c, _)| c)
            .collect();
        to.push(Line {
            text: text.trim_end().to_owned(),
            size: row.size(),
        });
    }
}

/// Leaves out what is blank in all lines, but for a few blanks between columns.
fn kept_columns(lines: &[Vec<char>]) -> Vec<bool> {
    let longest = lines.iter().map(Vec::len).max().unwrap_or(0);
    let mut blanks = 0;
    let kept = (0..longest).map(|place| {
        let is_blank = lines.iter().all(|line| line.get(place).is_none_or(|c| *c == ' '));
        blanks = if is_blank { blanks + 1 } else { 0 };
        blanks <= GAP
    });
    kept.collect()
}
