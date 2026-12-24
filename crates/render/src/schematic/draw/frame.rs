//! The frame around a sheet, and its title block.
//!
//! Ported from KiCad's common/drawing_sheet/drawing_sheet_default_description.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::*;
use ecad_nets::{Owner, Page};

use super::{paper::paper, words::plain};
use crate::{
    geometry::{self, Solid},
    schematic::painter::{FRAME, Level, Painter, Shade},
};

/// The frame and title block that KiCad uses unless told otherwise.
pub fn frame(p: &mut Painter, page: &Page) {
    const PEN: Nm = 150_000;
    let (w, h) = paper(&page.sheet().title.paper);
    // The inside of the margins, all 10 mm.
    let (w, h) = ((w - mm(20.0)).max(0), (h - mm(20.0)).max(0));
    let from = Point::mm(10.0, 10.0);
    let at = |x: Nm, y: Nm| from + Point::new(x, y);
    let mut line = |a: Point, b: Point| {
        let r = PEN as f64 / 2.0;
        p.add(Level::Frame, FRAME, Shade::Frame as u32, 0, &[Solid::Line { a, b, r }]);
    };
    let mut ring = |a: Point, b: Point| {
        geometry::edges(&geometry::corners(&Rect::around([a, b]))).for_each(|(a, b)| line(a, b));
    };
    for by in [0, mm(2.0)] {
        ring(at(by, by), at(w - by, h - by));
    }
    // From the lower right corner, as the title block is laid out.
    let low = |x: f64, y: f64| at(w - mm(x), h - mm(y));
    ring(low(110.0, 34.0), low(2.0, 2.0));
    for y in [5.5, 8.5, 12.5, 18.5] {
        line(low(110.0, y), low(2.0, y));
    }
    line(low(90.0, 8.5), low(90.0, 5.5));
    line(low(26.0, 8.5), low(26.0, 2.0));
    let (step, tick) = (mm(50.0), mm(2.0));
    let marks = |long: Nm| (1..=30).map(move |i| i * step).take_while(move |&x| x <= long);
    for x in marks(w) {
        line(at(x, 0), at(x, tick));
        line(at(x, h), at(x, h - tick));
    }
    for y in marks(h) {
        line(at(0, y), at(tick, y));
        line(at(w, y), at(w - tick, y));
    }
    let zone = |h| TextStyle {
        thickness: Some(PEN),
        ..plain(mm(1.3), h, VAlign::Middle)
    };
    let zones = |long: Nm| {
        (0..100)
            .map(move |i| i * step + step / 2)
            .take_while(move |&x| x <= long)
    };
    for (i, x) in zones(w).enumerate() {
        for y in [mm(1.0), h - mm(1.0)] {
            p.words(
                Shade::Zone as u32,
                &(i + 1).to_string(),
                at(x, y),
                0.0,
                &zone(HAlign::Left),
            );
        }
    }
    for (i, y) in zones(h).enumerate() {
        let letter = char::from_u32('A' as u32 + i as u32).unwrap_or('?').to_string();
        for x in [mm(1.0), w - mm(1.0)] {
            p.words(Shade::Zone as u32, &letter, at(x, y), 0.0, &zone(HAlign::Centre));
        }
    }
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
            p.words(Shade::Quiet as u32, &words, low(x, y), 0.0, &style);
        }
    }
}
