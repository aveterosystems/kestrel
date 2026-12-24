//! Symbols with their pins and fields.
//!
//! Ported from the Plot functions in KiCad's eeschema/sch_symbol.cpp and eeschema/sch_field.cpp.
//! Copyright (C) Jean-Pierre Charras, jp.charras at wanadoo.fr
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::borrow::Cow;

use ecad_model::*;
use ecad_nets::{Item, Owner, Page, bodies, pins};

use super::{
    pins::{pin_ends, pin_lines, pin_words},
    shapes::shape,
    words::boxed,
};
use crate::{
    geometry::{self, Solid},
    schematic::painter::{FADED, LINE, Level, MIL, PEN, Painter, Shade},
};

/// One symbol with its pins and fields.
pub fn symbol(p: &mut Painter, page: &Page, i: usize) {
    let sheet = page.sheet();
    let s = &sheet.symbols[i];
    let unit = page.unit(s);
    let def = s.def.and_then(|d| sheet.library.get(d));
    let faded = if s.do_not_fit { FADED } else { 0 };
    let go = |q: Point| s.apply(q);
    // Which way the symbol's own axes run on the sheet.
    let (right, down) = (go(Point::new(1, 0)) - s.place.at, go(Point::new(0, 1)) - s.place.at);
    let mut body = Rect::EMPTY;
    for u in bodies(sheet, s, unit) {
        for drawn in &u.shapes {
            let solids = shape(p, drawn, go, Shade::Line as u32, faded);
            body = solids.iter().fold(body, |r, s| r.union(s.bounds()));
        }
        for t in u.texts.iter().filter(|t| t.visible) {
            let words = page.shown(Owner::Symbol(i), &t.text);
            let level = t.angle.rem_euclid(180.0) == 0.0;
            let flat = (right.x != 0) == level;
            let colour = Shade::Line as u32 | faded;
            if let Some((w, h)) = t.boxed {
                let turned = SchText {
                    angle: if flat { 0.0 } else { 90.0 },
                    ..t.clone()
                };
                let area = Rect::around([go(t.at), go(t.at + Point::new(w, h))]);
                boxed(p, colour, &words, &turned, area, t.style.size.1 * 4 / 5);
                continue;
            }
            let mut style = t.style.clone();
            let back = match (level, flat) {
                (true, true) => right.x < 0,
                (true, false) => right.y > 0,
                (false, true) => down.x > 0,
                (false, false) => down.y < 0,
            };
            if back {
                style.h = match style.h {
                    HAlign::Left => HAlign::Right,
                    HAlign::Centre => HAlign::Centre,
                    HAlign::Right => HAlign::Left,
                };
            }
            if right.x * down.y - down.x * right.y < 0 && level == (right.x > 0) {
                style.v = match style.v {
                    VAlign::Top => VAlign::Bottom,
                    VAlign::Middle => VAlign::Middle,
                    VAlign::Bottom => VAlign::Top,
                };
            }
            p.words(colour, &words, go(t.at), if flat { 0.0 } else { 90.0 }, &style);
        }
    }
    let mut whole = body;
    for (k, pin) in pins(sheet, s, unit).enumerate() {
        let (from, to) = pin_ends(s, pin);
        // The circle that shows an open end is part of a pin.
        whole = whole.union(Rect::around([from, to]).grown(15 * MIL));
        if pin.visible {
            pin_lines(p, pin, from, to, faded);
            if let Some(def) = def {
                pin_words(p, def, pin, from, to, faded);
            }
        }
        // A hidden pin still joins things, but nothing shows where to click it.
        if pin.visible {
            p.hit(Item::Pin(i as u32, k as u32), Solid::Line { a: from, b: to, r: 0.0 });
        }
    }
    let power = def.is_some_and(|d| d.power);
    for (k, f) in s.properties.iter().enumerate().filter(|(_, f)| f.text.visible) {
        let words: Cow<str> = match &*f.name {
            "Reference" => page.full_reference(s).into(),
            _ => page.shown(Owner::Symbol(i), &f.text.text),
        };
        let shade = match &*f.name {
            "Reference" => Shade::Ink,
            "Value" if power => Shade::Ink,
            _ => Shade::Quiet,
        };
        let t = &f.text;
        let area = p.words(shade as u32 | faded, &words, t.at, t.angle, &t.style);
        area.into_iter().for_each(|a| p.hit(Item::Field(i as u32, k as u32), a));
    }
    // Something without a drawing is still there, at its place.
    let area = [body, whole].into_iter().find(|r| !r.is_empty());
    let area = area.unwrap_or(Rect::around([s.place.at]).grown(50 * MIL));
    p.hit(Item::Symbol(i as u32), Solid::upright(&area));
    if s.do_not_fit && !body.is_empty() {
        let more = |i: fn(Point) -> Nm| (i(body.min) - i(whole.min)).max(i(whole.max) - i(body.max)) as f64;
        let (x, y) = (more(|p| p.x), more(|p| p.y));
        let x = (x * 0.6).max(y * 0.3);
        let y = (y * 0.6).max(x * 0.3);
        let by = Point::new(x.round() as Nm, y.round() as Nm);
        let [a, b, c, d] = geometry::corners(&Rect {
            min: body.min - by,
            max: body.max + by,
        });
        let r = 1.5 * PEN as f64;
        let cross = [(a, c), (b, d)].map(|(a, b)| Solid::Line { a, b, r });
        p.add(Level::Cross, LINE, Shade::Error as u32, 0, &cross);
    }
}
