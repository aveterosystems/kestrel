use ecad_model::*;

use super::{glyphs::LINES, markup::plain, *};

fn style() -> TextStyle {
    TextStyle {
        size: (MM, MM),
        thickness: Some(150_000),
        bold: false,
        italic: false,
        mirrored: false,
        h: HAlign::Left,
        v: VAlign::Middle,
        face: None,
    }
}

#[test]
fn the_font_is_whole() {
    assert_eq!(LINES.len(), 65487);
    // "JZ" is the space: from -8 to 8.
    assert!((glyph(0).width - 16.0 / 21.0).abs() < 1e-9);
    let h = glyph(glyph_index('H'));
    assert_eq!(h.strokes.len(), 3);
    let top = h.strokes.iter().flatten().map(|p| p[1]).fold(0.0, f64::min);
    assert!((top + 20.0 / 21.0).abs() < 1e-9, "{top}");
    assert_eq!(glyph_index('\u{10FFFF}'), glyph_index('?'));
}

#[test]
fn markup_nests_and_leaves_loose_marks_alone() {
    assert_eq!(plain("~{RST}_A"), "RST_A");
    assert_eq!(plain("a^{b~{c}}d"), "abcd");
    assert_eq!(plain("1~2 ~{open"), "1~2 ~{open");
    let all = strokes("~{A}", &style());
    assert_eq!(all.len(), strokes("A", &style()).len() + 1);
}

#[test]
fn alignment_moves_the_text() {
    let x = |h| {
        let s = strokes("HH", &TextStyle { h, ..style() });
        s.iter().flatten().map(|p| p[0]).fold(f64::MAX, f64::min)
    };
    assert!(x(HAlign::Left) > 0.0 && x(HAlign::Centre) < 0.0 && x(HAlign::Right) < x(HAlign::Centre));
    let y = |v| strokes("H\nH", &TextStyle { v, ..style() })[0][0][1];
    assert_eq!(strokes("H\n", &style()), strokes("H", &style()));
    assert!(y(VAlign::Top) > y(VAlign::Middle) && y(VAlign::Middle) > y(VAlign::Bottom));
}

#[test]
fn variables_are_filled_in() {
    let mut board = Board::default();
    board.title.revision = "B".into();
    let f = |s| resolve(s, LayerId(0), None, &board);
    assert_eq!(f("rev ${REVISION}, ${NOBODY} ${open"), "rev B, ${NOBODY} ${open");
}
