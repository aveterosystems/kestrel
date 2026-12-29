//! The frame around a sheet, and its title block.
//!
//! Ported from KiCad's common/drawing_sheet/drawing_sheet_default_description.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::*;
use ecad_nets::{Owner, Page, paper};

use super::words::plain;
use crate::{
    geometry::{self, Solid},
    schematic::painter::{FRAME, Level, Painter, Shade},
};

/// The width of lines, and of letters that are not bold.
const PEN: Nm = 150_000;

/// The frame and title block that KiCad uses unless told otherwise.
pub fn frame(p: &mut Painter, page: &Page) {
    let (w, h) = paper(&page.sheet().title.paper);
    let area = Area {
        w: (w - mm(20.0)).max(0),
        h: (h - mm(20.0)).max(0),
    };
    for by in [0, mm(2.0)] {
        ring(p, area.at(by, by), area.at(area.w - by, area.h - by));
    }
    zones(p, &area);
    title_block(p, &area);
    title_words(p, page, &area);
}

/// The inside of the margins, all 10 mm.
struct Area {
    w: Nm,
    h: Nm,
}

impl Area {
    fn at(&self, x: Nm, y: Nm) -> Point {
        Point::mm(10.0, 10.0) + Point::new(x, y)
    }

    /// From the lower right corner in millimetres, as the title block is laid out.
    fn low(&self, x: f64, y: f64) -> Point {
        self.at(self.w - mm(x), self.h - mm(y))
    }
}

fn line(p: &mut Painter, a: Point, b: Point) {
    let r = PEN as f64 / 2.0;
    p.add(Level::Frame, FRAME, Shade::Frame as u32, 0, &[Solid::Line { a, b, r }]);
}

fn ring(p: &mut Painter, a: Point, b: Point) {
    let corners = geometry::corners(&Rect::around([a, b]));
    geometry::edges(&corners).for_each(|(a, b)| line(p, a, b));
}

/// How large the squares are that the marks along the frame make.
const SQUARE: Nm = 50 * MM;

/// The square of the frame that a place is in, such as `B3`.
pub fn square(at: Point) -> String {
    let within = |v: Nm| (v - 10 * MM).max(0) / SQUARE;
    format!("{}{}", letter(within(at.y)), within(at.x) + 1)
}

fn letter(row: Nm) -> char {
    char::from_u32('A' as u32 + row as u32).unwrap_or('?')
}

/// Marks along the frame every 50 mm, with numbers across and letters down between them.
fn zones(p: &mut Painter, area: &Area) {
    let &Area { w, h } = area;
    let (step, tick) = (SQUARE, mm(2.0));
    let marks = |long: Nm| (1..=30).map(move |i| i * step).take_while(move |&x| x <= long);
    for x in marks(w) {
        line(p, area.at(x, 0), area.at(x, tick));
        line(p, area.at(x, h), area.at(x, h - tick));
    }
    for y in marks(h) {
        line(p, area.at(0, y), area.at(tick, y));
        line(p, area.at(w, y), area.at(w - tick, y));
    }
    let middles = |long: Nm| {
        let all = (0..100).map(move |i| i * step + step / 2);
        all.take_while(move |&x| x <= long)
    };
    let mut name = |text: &str, at: Point, side: HAlign| {
        let style = TextStyle {
            thickness: Some(PEN),
            ..plain(mm(1.3), side, VAlign::Middle)
        };
        p.words(Shade::Zone as u32, text, at, 0.0, &style);
    };
    for (i, x) in middles(w).enumerate() {
        for y in [mm(1.0), h - mm(1.0)] {
            name(&(i + 1).to_string(), area.at(x, y), HAlign::Left);
        }
    }
    for (i, y) in middles(h).enumerate() {
        let letter = letter(i as Nm).to_string();
        for x in [mm(1.0), w - mm(1.0)] {
            name(&letter, area.at(x, y), HAlign::Centre);
        }
    }
}

fn title_block(p: &mut Painter, area: &Area) {
    ring(p, area.low(110.0, 34.0), area.low(2.0, 2.0));
    for y in [5.5, 8.5, 12.5, 18.5] {
        line(p, area.low(110.0, y), area.low(2.0, y));
    }
    line(p, area.low(90.0, 8.5), area.low(90.0, 5.5));
    line(p, area.low(26.0, 8.5), area.low(26.0, 2.0));
}

fn title_words(p: &mut Painter, page: &Page, area: &Area) {
    // In a text this is the name of the project's file, but here that of the sheet's own.
    let file = &page.sheet().file;
    let file = format!("File: {}", file.rsplit('/').next().unwrap_or(file));
    for (x, y, text) in [
        (87.0, 6.9, "Date: ${ISSUE_DATE}"),
        (24.0, 6.9, "Rev: ${REVISION}"),
        (109.0, 6.9, "Size: ${PAPER}"),
        (24.0, 4.1, "Id: ${#}/${##}"),
        (109.0, 10.7, "Title: ${TITLE}"),
        (109.0, 14.3, &file),
        (109.0, 17.0, "Sheet: ${SHEETPATH}"),
        (109.0, 20.0, "${COMPANY}"),
        (109.0, 23.0, "${COMMENT1}"),
        (109.0, 26.0, "${COMMENT2}"),
        (109.0, 29.0, "${COMMENT3}"),
        (109.0, 32.0, "${COMMENT4}"),
    ] {
        let title = y == 10.7;
        let bold = title || x == 24.0 && y == 6.9 || y == 20.0;
        let size = mm(if title { 2.0 } else { 1.5 });
        let style = TextStyle {
            thickness: Some(if bold { size / 5 } else { PEN }),
            bold,
            italic: title,
            ..plain(size, HAlign::Left, VAlign::Middle)
        };
        let words = page.shown(Owner::Sheet, text);
        if !words.contains("${") {
            p.words(Shade::Quiet as u32, &words, area.low(x, y), 0.0, &style);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_are_counted_from_the_corner_of_the_frame() {
        let at = |x, y| square(Point::mm(x, y));
        assert_eq!([at(11.0, 11.0), at(59.9, 60.1), at(130.0, 75.0)], ["A1", "B1", "B3"]);
        // Something in the margin still has one.
        assert_eq!(at(2.0, 3.0), "A1");
    }
}
