//! What charts and drawings in the panels are made of: words, lines and dots, painted at a place.

use gpui::{
    App, Bounds, Font, FontWeight, Hsla, PathBuilder, Pixels, Point, TextAlign, TextRun, Window, fill, font, point, px,
    size,
};

fn shaped(text: &str, size: f32, ink: Hsla, window: &Window) -> gpui::ShapedLine {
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

/// How wide words are, in interface pixels.
pub(crate) fn width_of(text: &str, size: f32, window: &Window) -> f32 {
    shaped(text, size, gpui::black(), window).width.into()
}

/// Writes with its middle at a place.
pub(crate) fn write(text: &str, middle: Point<Pixels>, size: f32, ink: Hsla, window: &mut Window, cx: &mut App) {
    let line = shaped(text, size, ink, window);
    let at = middle - point(line.width / 2., px(size * 0.62));
    // A word that cannot be drawn is only left out.
    let _ = line.paint(at, px(size * 1.24), TextAlign::Left, None, window, cx);
}

/// Writes from a place to the right, or to the left with `back`. The height is that of its middle.
pub(crate) fn write_from(
    text: &str,
    at: Point<Pixels>,
    back: bool,
    size: f32,
    ink: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let line = shaped(text, size, ink, window);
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

/// A line through places, in pixels wide.
pub(crate) fn line(points: &[Point<Pixels>], wide: f32, ink: Hsla, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(wide));
    path.add_polygon(points, false);
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}

/// A dot with a ring of the ground round it, so that it stands off the line.
pub(crate) fn dot(at: Point<Pixels>, ink: Hsla, ground: Hsla, window: &mut Window) {
    for (wide, ink) in [(12., ground), (8., ink)] {
        let dot = Bounds::centered_at(at, size(px(wide), px(wide)));
        window.paint_quad(fill(dot, ink).corner_radii(px(wide / 2.)));
    }
}
