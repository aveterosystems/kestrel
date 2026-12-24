//! Why a layer may differ from KiCad's: things on it that the board does not hold in full, or that
//! KiCad 10.0.0 draws in another way than 10.0.9, whose source this crate follows.

use ecad_model::{Board, Layer, LayerKind};

/// What starts such a thing in a board file, a word it must hold, and why it differs.
const ON_ONE_LAYER: [(&str, &str, &str); 14] = [
    ("dimension", "", "dimensions are drawn anew when KiCad reads them"),
    ("gr_text_box", "", "lines of text boxes are not broken"),
    ("fp_text_box", "", "lines of text boxes are not broken"),
    ("table_cell", "", "lines of text boxes are not broken"),
    ("barcode", "", "barcodes are not in the board"),
    ("image", "", "images are not in the board"),
    ("gr_text", "(face", "the font is not on this computer"),
    ("fp_text", "(face", "the font is not on this computer"),
    ("property", "(face", "the font is not on this computer"),
    ("gr_text", "${DRC_", "10.0.0 draws notes to the rule checks"),
    ("gr_text", "${ERC_", "10.0.0 draws notes to the rule checks"),
    (
        "gr_text",
        VARIABLE,
        "the project's own text variables are not in the board",
    ),
    (
        "fp_text",
        VARIABLE,
        "the project's own text variables are not in the board",
    ),
    (
        "property",
        VARIABLE,
        "the project's own text variables are not in the board",
    ),
];

/// Stands for any variable that the board file sets in a property of its own.
const VARIABLE: &str = "${}";

/// Boards that differ for reasons of their own, on layers whose name holds the second word.
const ONE_BY_ONE: [(&str, &str, &str); 4] = [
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
];

/// The reasons known for this board and layer.
pub fn known(name: &str, file: &str, board: &Board, layer: &Layer, distance: f64) -> Vec<&'static str> {
    let quoted = format!("\"{}\"", layer.name);
    let own = own_variables(file);
    let mut out: Vec<_> = ON_ONE_LAYER
        .iter()
        .filter(|(start, word, _)| nodes(file, start).any(|n| n.contains(&quoted) && holds(n, word, &own)))
        .map(|&(_, _, why)| why)
        .collect();
    let mask = layer.kind == LayerKind::Mask;
    if (mask || matches!(layer.kind, LayerKind::Copper(_))) && file.contains("(padstack") {
        out.push("pads and vias of another shape on each layer are not in the board");
    }
    if mask && nodes(file, "via").any(|n| n.contains("(tenting")) {
        out.push("vias with a tenting of their own are not in the board");
    }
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

fn holds(node: &str, word: &str, own: &[String]) -> bool {
    match word {
        VARIABLE => own.iter().any(|v| node.contains(v)),
        _ => node.contains(word),
    }
}

/// The variables that properties of the board itself set, as a text names them.
fn own_variables(file: &str) -> Vec<String> {
    let lines = file.lines().filter_map(|l| {
        let inner = l.strip_prefix("  (property \"").or(l.strip_prefix("\t(property \""))?;
        inner.split_once('"')
    });
    lines.map(|(name, _)| format!("${{{name}}}")).collect()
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
