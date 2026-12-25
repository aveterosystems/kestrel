//! Why a layer may differ from KiCad's: things on it that the board does not hold in full, or that
//! KiCad 10.0.0 draws in another way than 10.0.9, whose source this crate follows.

use ecad_model::{Board, Layer, LayerKind};

/// What starts such a thing in a board file, a word it must hold, and why it differs.
const ON_ONE_LAYER: [(&str, &str, &str); 5] = [
    ("dimension", "", "dimensions are drawn anew when KiCad reads them"),
    ("barcode", "", "barcodes are not in the board"),
    ("gr_text", "(face", "the font is not on this computer"),
    ("fp_text", "(face", "the font is not on this computer"),
    ("property", "(face", "the font is not on this computer"),
];

/// Boards that differ for reasons of their own, on layers whose name holds the second word.
const ONE_BY_ONE: [(&str, &str, &str); 7] = [
    (
        "padstacks_complex",
        "In2.Cu",
        "KiCad draws nothing of a pad with a height below zero",
    ),
    (
        "padstacks_complex",
        "B.Mask",
        "10.0.0 opens the mask at the back as wide as the front of a pad with a shape on every layer",
    ),
    (
        "issue25650",
        ".Cu",
        "far off the largest place KiCad can hold, where its numbers run over",
    ),
    (
        "issue14549_2",
        ".Mask",
        "10.0.0 draws a circle without a width as nothing",
    ),
    (
        "reverse_via",
        "Dwgs",
        "the middle of an arc is too far out for KiCad's numbers",
    ),
    ("issue24264", "Cmts", "10.0.0 leaves out a line without a length"),
    (
        "issue5567",
        "F.Cu",
        "10.0.0 asks the project what ${REVISION} is before the title block",
    ),
];

/// The reasons known for this board and layer.
pub fn known(name: &str, file: &str, board: &Board, layer: &Layer, distance: f64) -> Vec<&'static str> {
    let quoted = format!("\"{}\"", layer.name);
    let mut out: Vec<_> = ON_ONE_LAYER
        .iter()
        .filter(|(start, word, _)| nodes(file, start).any(|n| n.contains(&quoted) && n.contains(word)))
        .map(|&(_, _, why)| why)
        .collect();
    let mask = layer.kind == LayerKind::Mask;
    let hole = |n: &str| n.contains("np_thru_hole") && n.contains("(layers \"*.Mask\")");
    if mask && nodes(file, "pad").any(hole) {
        out.push("a bare hole on no copper layer looks like any other in the board");
    }
    // KiCad cuts the corners of the pieces it joins openings with.
    if mask && distance < board.limits.mask_min_width as f64 / 2000.0 {
        out.push("openings are joined with round corners, not cut ones");
    }
    let one = ONE_BY_ONE
        .iter()
        .filter(|(b, l, _)| name.contains(b) && layer.name.contains(l));
    out.extend(one.map(|&(_, _, why)| why));
    out.dedup();
    out
}

/// Every node of a file that starts with this word, whole.
fn nodes<'a>(file: &'a str, word: &str) -> impl Iterator<Item = &'a str> {
    let start = format!("({word}");
    let ends = |c: char| c.is_whitespace() || c == ')';
    let found: Vec<usize> = file.match_indices(&start).map(|(i, _)| i).collect();
    found
        .into_iter()
        .filter(move |i| file[i + start.len()..].starts_with(ends))
        .map(|i| node(&file[i..]))
}

/// The text up to the bracket that closes its first one.
fn node(text: &str) -> &str {
    let (mut depth, mut quoted, mut escaped) = (0, false, false);
    for (i, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &text[..=i];
        }
    }
    text
}
