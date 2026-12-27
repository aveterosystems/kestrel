//! Whether a page is set in two columns. Those are read one after the other, while the columns of a table belong
//! together row by row.

use super::rows::{Piece, Row};

/// A part of a page this short isn't taken for two columns.
const LEAST_ROWS: usize = 6;
/// How much of its column a line of running text fills.
const FULL: f64 = 0.6;
/// The words in a line of running text, at least.
const WORDS: usize = 4;
/// The rows above two columns that are taken for their headings.
const HEADINGS: usize = 2;

/// The rows in the order they are read in, in parts that are each written out by themselves.
pub(super) fn in_order(rows: Vec<Row>) -> Vec<Vec<Row>> {
    let Some(gutter) = gutter(&rows) else {
        return vec![rows];
    };
    let mut parts = Vec::new();
    let mut whole: Vec<Row> = Vec::new();
    let is_free = |row: &Row| !row.pieces.iter().any(|piece| crosses(piece, gutter));
    for band in rows.chunk_by(|a, b| is_free(a) == is_free(b)) {
        let Some((start, end)) = two_columns(band, gutter).filter(|_| is_free(&band[0])) else {
            whole.extend_from_slice(band);
            continue;
        };
        whole.extend_from_slice(&band[..start]);
        let (left, right) = split(&band[start..end], gutter);
        parts.extend([std::mem::take(&mut whole), left, right]);
        whole.extend_from_slice(&band[end..]);
    }
    parts.push(whole);
    parts.retain(|part| !part.is_empty());
    parts
}

fn crosses(piece: &Piece, x: f64) -> bool {
    piece.left < x && piece.right > x
}

/// The place near the middle that the most rows leave free, if they have something on both sides of it.
fn gutter(rows: &[Row]) -> Option<f64> {
    let all = || rows.iter().flat_map(|row| &row.pieces);
    let left = all().map(|piece| piece.left).fold(f64::INFINITY, f64::min);
    let right = all().map(|piece| piece.right).fold(f64::NEG_INFINITY, f64::max);
    let is_split = |row: &&Row, x: f64| {
        let has_left = row.pieces.iter().any(|piece| piece.right <= x);
        let has_right = row.pieces.iter().any(|piece| piece.left >= x);
        has_left && has_right && !row.pieces.iter().any(|piece| crosses(piece, x))
    };
    let places = (0..=40).map(|step| left + (right - left) * (0.4 + 0.2 * f64::from(step) / 40.0));
    let counted = places.map(|x| (rows.iter().filter(|row| is_split(row, x)).count(), x));
    let most: Vec<(usize, f64)> = counted.filter(|(count, _)| *count >= LEAST_ROWS).collect();
    let best = most.iter().map(|(count, _)| *count).max()?;
    // The middle of the free strip, as lines of text on the left end at different places.
    let free: Vec<f64> = most
        .iter()
        .filter(|(count, _)| *count == best)
        .map(|(_, x)| *x)
        .collect();
    free.get(free.len() / 2).copied()
}

/// Which of the rows have running text on both sides of the gutter, if that is not a table. A drawing can stand above or
/// below them.
fn two_columns(rows: &[Row], gutter: f64) -> Option<(usize, usize)> {
    let (left, right) = split(rows, gutter);
    let sides = [width(&left), width(&right)];
    let full = |row: &Row| {
        let is_full = |piece: &Piece| {
            let side = sides[usize::from(piece.left >= gutter)];
            piece.right - piece.left > FULL * side && piece.text.split(' ').count() >= WORDS
        };
        let on = |is_right: bool| row.pieces.iter().any(|p| (p.left >= gutter) == is_right && is_full(p));
        [on(false), on(true)]
    };
    let full: Vec<[bool; 2]> = rows.iter().map(full).collect();
    // The stretch where most rows are full: each of those counts for it, and each other one against it.
    let (mut best, mut stretch) = ((0.0, 0, 0), (0.0, 0));
    for (place, sides) in full.iter().enumerate() {
        if stretch.0 <= 0.0 {
            stretch = (0.0, place);
        }
        stretch.0 += f64::from(u8::from(sides[0]) + u8::from(sides[1])) - 0.6;
        if stretch.0 > best.0 {
            best = (stretch.0, stretch.1, place + 1);
        }
    }
    let (_, start, end) = best;
    let is_running_text = |side: usize| {
        let is_there = |row: &&Row| row.pieces.iter().any(|piece| (piece.left >= gutter) == (side == 1));
        let count = full[start..end].iter().filter(|sides| sides[side]).count();
        count >= LEAST_ROWS && count * 2 >= rows[start..end].iter().filter(is_there).count()
    };
    // The headings above belong to it.
    (is_running_text(0) && is_running_text(1)).then_some((start.saturating_sub(HEADINGS), end))
}

fn width(rows: &[Row]) -> f64 {
    let all = || rows.iter().flat_map(|row| &row.pieces);
    let left = all().map(|piece| piece.left).fold(f64::INFINITY, f64::min);
    all().map(|piece| piece.right).fold(left, f64::max) - left
}

fn split(rows: &[Row], gutter: f64) -> (Vec<Row>, Vec<Row>) {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for row in rows {
        let (one, other): (Vec<Piece>, Vec<Piece>) = row.pieces.iter().cloned().partition(|piece| piece.left < gutter);
        left.extend((!one.is_empty()).then_some(Row { pieces: one }));
        right.extend((!other.is_empty()).then_some(Row { pieces: other }));
    }
    (left, right)
}
