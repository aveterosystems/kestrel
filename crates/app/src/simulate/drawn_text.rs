//! A word written into a drawing in the panel or over the board.

use gpui::{App, Font, FontWeight, Hsla, Pixels, Point, TextAlign, TextRun, Window, font, point, px};

fn line(text: &str, size: f32, ink: Hsla, window: &Window) -> gpui::ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: Font {
            weight: FontWeight::MEDIUM,
            ..font("IBM Plex Sans Condensed")
        },
        color: ink,
        ..Default::default()
    };
    let text = text.to_owned().into();
    window.text_system().shape_line(text, px(size), &[run], None)
}

/// Writes with its middle at a place.
pub(super) fn write(text: &str, middle: Point<Pixels>, size: f32, ink: Hsla, window: &mut Window, cx: &mut App) {
    let line = line(text, size, ink, window);
    let at = middle - point(line.width / 2., px(size * 0.62));
    // A word that cannot be drawn is only left out.
    let _ = line.paint(at, px(size * 1.24), TextAlign::Left, None, window, cx);
}

/// Writes from a place to the right, or to the left with `back`. The height is that of its middle.
pub(super) fn write_from(
    text: &str,
    at: Point<Pixels>,
    back: bool,
    size: f32,
    ink: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let line = line(text, size, ink, window);
    let along = if back { line.width } else { px(0.) };
    let _ = line.paint(
        at - point(along, px(size * 0.62)),
        px(size * 1.24),
        TextAlign::Left,
        None,
        window,
        cx,
    );
}
