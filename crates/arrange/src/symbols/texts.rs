//! The room a text takes.

use ecad_model::{HAlign, Nm, Point, Rect, TextStyle, VAlign};

/// The height of letters on a sheet, KiCad's usual 50 mil.
pub(crate) const SIZE: Nm = 1_270_000;

/// Letters as KiCad first makes them.
pub(crate) fn letters(size: Nm, h: HAlign, v: VAlign) -> TextStyle {
    TextStyle {
        size: (size, size),
        thickness: None,
        bold: false,
        italic: false,
        mirrored: false,
        h,
        v,
        face: None,
    }
}

/// The box around the letters of a text, without the room that KiCad adds above and below.
pub(crate) fn extent(text: &str, at: Point, angle: f64, style: &TextStyle) -> Rect {
    let shown = ecad_text::plain(&ecad_text::unescape(text));
    let lines = shown.trim_end_matches('\n').split('\n').count() as Nm;
    let wide = ecad_text::width(&shown, style).max(0.0) as Nm + style.size.0 / 8;
    let high = style.size.1 + (lines - 1) * style.size.1 * 8 / 5;
    let left = match style.h {
        HAlign::Left => 0,
        HAlign::Centre => -wide / 2,
        HAlign::Right => -wide,
    };
    let top = match style.v {
        VAlign::Top => 0,
        VAlign::Middle => -high / 2,
        VAlign::Bottom => -high,
    };
    let corners = [Point::new(left, top), Point::new(left + wide, top + high)];
    Rect::around(corners.map(|p| p.rotated(angle) + at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_reaches_away_from_the_side_it_is_held_at() {
        let level = |h| extent("VCC", Point::ZERO, 0.0, &letters(SIZE, h, VAlign::Middle));
        assert!(level(HAlign::Left).min.x == 0 && level(HAlign::Right).max.x == 0);
        let up = extent("VCC", Point::ZERO, 90.0, &letters(SIZE, HAlign::Left, VAlign::Bottom));
        assert!(up.max.y == 0 && up.max.x == 0 && up.min.y < -2 * SIZE, "{up:?}");
    }
}
