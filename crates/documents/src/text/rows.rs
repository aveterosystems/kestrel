//! Letters into pieces of text, and pieces into rows. All lengths are in points.

use super::Letter;

/// Letters on one line are at the same height but for this much of their size.
const SAME_BASE: f64 = 0.12;
/// A gap that makes a space, as part of the size of the letters.
const SPACE: f64 = 0.18;
/// A gap that starts another piece, such as the next cell of a table.
const NEXT_PIECE: f64 = 0.9;
/// How far letters are raised or lowered at most.
const OFF: f64 = 0.6;
/// How far cells of one row may be off each other.
const SAME_ROW: f64 = 0.3;

/// Letters without a wide gap between them.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Piece {
    pub text: String,
    pub left: f64,
    pub right: f64,
    pub base: f64,
    pub size: f64,
}

/// Pieces at the same height, from left to right.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Row {
    pub pieces: Vec<Piece>,
}

impl Row {
    pub(super) fn base(&self) -> f64 {
        self.pieces.first().map_or(0.0, |piece| piece.base)
    }

    pub(super) fn size(&self) -> f64 {
        self.pieces.iter().map(|piece| piece.size).fold(0.0, f64::max)
    }
}

/// The rows of a page, from top to bottom.
pub(super) fn rows(letters: Vec<Letter>) -> Vec<Row> {
    let lines: Vec<Vec<Letter>> = bases(letters).into_iter().flat_map(runs).collect();
    let mut pieces: Vec<Piece> = bases(lifted(lines))
        .into_iter()
        .flat_map(runs)
        .filter_map(piece)
        .collect();
    pieces.sort_by(|a, b| a.base.total_cmp(&b.base));
    let mut rows: Vec<Row> = Vec::new();
    for piece in pieces {
        let near = SAME_ROW * piece.size;
        match rows.last_mut().filter(|row| piece.base - row.base() < near) {
            Some(row) => row.pieces.push(piece),
            None => rows.push(Row { pieces: vec![piece] }),
        }
    }
    for row in &mut rows {
        row.pieces.sort_by(|a, b| a.left.total_cmp(&b.left));
    }
    rows
}

/// Letters by the line they stand on.
fn bases(mut letters: Vec<Letter>) -> Vec<Vec<Letter>> {
    letters.sort_by(|a, b| a.base.total_cmp(&b.base));
    let mut bases: Vec<Vec<Letter>> = Vec::new();
    for letter in letters {
        let is_same = |line: &&mut Vec<Letter>| {
            let first = line.first();
            first.is_some_and(|first| letter.base - first.base <= SAME_BASE * first.size.min(letter.size))
        };
        match bases.last_mut().filter(is_same) {
            Some(line) => line.push(letter),
            None => bases.push(vec![letter]),
        }
    }
    bases
}

/// The letters of one line, parted where there is a wide gap.
fn runs(mut letters: Vec<Letter>) -> Vec<Vec<Letter>> {
    letters.sort_by(|a, b| a.left.total_cmp(&b.left));
    let mut runs: Vec<Vec<Letter>> = Vec::new();
    let (mut right, mut size) = (f64::NEG_INFINITY, 0.0);
    for letter in letters {
        let is_blank = letter.text.trim().is_empty();
        let is_near = letter.left - right < NEXT_PIECE * letter.size.max(size);
        let end = letter.right;
        match runs.last_mut().filter(|_| is_near) {
            Some(run) if is_blank => run.push(letter),
            None if is_blank => {}
            Some(run) => {
                (right, size) = (right.max(end), letter.size);
                run.push(letter);
            }
            None => {
                (right, size) = (end, letter.size);
                runs.push(vec![letter]);
            }
        }
    }
    runs
}

/// The text of a run, with its spaces.
fn piece(run: Vec<Letter>) -> Option<Piece> {
    let mut letters = run.into_iter();
    let first = letters.next()?;
    let mut last = (first.text.clone(), first.left);
    let mut is_after_space = false;
    let mut piece = Piece {
        text: first.text,
        left: first.left,
        right: first.right,
        base: first.base,
        size: first.size,
    };
    for letter in letters {
        if letter.text.trim().is_empty() {
            is_after_space = true;
            continue;
        }
        // Some programs make letters bold by drawing them twice.
        if last.0 == letter.text && letter.left - last.1 < 0.1 * letter.size {
            continue;
        }
        let gap = (letter.left - piece.right) / letter.size;
        if gap > SPACE || (is_after_space && gap > 0.0) {
            piece.text.push(' ');
        }
        piece.text.push_str(&letter.text);
        piece.right = piece.right.max(letter.right);
        piece.size = piece.size.max(letter.size);
        last = (letter.text, letter.left);
        is_after_space = false;
    }
    Some(piece)
}

/// Where a run is, and how large its letters are.
struct Place {
    left: f64,
    right: f64,
    base: f64,
    size: f64,
}

/// Puts raised and lowered letters on the line of the text they belong to, so that `V` and its `IN` become one word.
fn lifted(mut runs: Vec<Vec<Letter>>) -> Vec<Letter> {
    runs.sort_by(|a, b| a[0].base.total_cmp(&b[0].base));
    let place = |run: &Vec<Letter>| Place {
        left: run[0].left,
        right: run.iter().map(|letter| letter.right).fold(run[0].right, f64::max),
        base: run[0].base,
        size: run.iter().map(|letter| letter.size).fold(0.0, f64::max),
    };
    let places: Vec<Place> = runs.iter().map(place).collect();
    let largest = places.iter().map(|place| place.size).fold(0.0, f64::max);
    let mut bases = Vec::new();
    for (number, small) in places.iter().enumerate() {
        let is_near = |other: &usize| (places[*other].base - small.base).abs() < OFF * largest;
        let before = (0..number).rev().take_while(is_near);
        let after = (number + 1..places.len()).take_while(is_near);
        let hosts = before
            .chain(after)
            .filter(|host| hangs_on(small, &places[*host], &runs[*host]));
        let off = |host: usize| (places[host].base - small.base).abs();
        let host = hosts.min_by(|a, b| off(*a).total_cmp(&off(*b)));
        bases.push(host.map_or(small.base, |host| places[host].base));
    }
    for (run, base) in runs.iter_mut().zip(bases) {
        run.iter_mut().for_each(|letter| letter.base = base);
    }
    runs.into_iter().flatten().collect()
}

/// Whether small letters hang on larger ones: before them, after them, or in a gap between two.
fn hangs_on(small: &Place, host: &Place, letters: &[Letter]) -> bool {
    let reach = 0.35 * host.size;
    let is_free = |letter: &Letter| {
        letter.text.trim().is_empty()
            || letter.right < small.left + 0.1 * host.size
            || letter.left > small.right - 0.1 * host.size
    };
    host.size > 1.04 * small.size
        && (host.base - small.base).abs() < OFF * host.size
        && small.left < host.right + reach
        && small.right > host.left - reach
        && letters.iter().all(is_free)
}
