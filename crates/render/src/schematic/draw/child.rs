//! Child sheets.
//!
//! Ported from the Plot functions in KiCad's eeschema/sch_sheet.cpp.
//! Copyright (C) Jean-Pierre Charras, jp.charras at wanadoo.fr
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::*;
use ecad_nets::{Item, Owner, Page};

use super::labels::sheet_pin;
use crate::{
    geometry::{self, Solid},
    schematic::painter::{LINE, Level, PEN, Painter, Shade, WIRE, own},
};

/// A child sheet with its names and pins.
pub fn child(p: &mut Painter, page: &Page, i: usize) {
    let c = &page.sheet().children[i];
    let area = Rect::around([c.at, c.at + Point::new(c.size.0, c.size.1)]);
    let solid = Solid::upright(&area);
    let inside = c.fill.map_or(Shade::Body as u32, |colour| own(colour, true));
    let edge = c.border.map_or(Shade::Bus as u32, |colour| own(colour, false));
    p.add(Level::Fill, LINE, inside, 0, std::slice::from_ref(&solid));
    let [a, b, d, e] = geometry::corners(&area);
    p.strokes(WIRE, edge, PEN, &[a, b, d, e, a]);
    p.hit(Item::Sheet(i as u32), solid);
    for f in c.properties.iter().filter(|f| f.text.visible) {
        let (name, file) = (&*f.name == "Sheetname", &*f.name == "Sheetfile");
        let mut words = page.shown(Owner::Child(i), &f.text.text);
        if file {
            words = format!("File: {words}").into();
        }
        let shade = if name { Shade::Ink } else { Shade::Quiet };
        let hit = p.words(shade as u32, &words, f.text.at, f.text.angle, &f.text.style);
        hit.into_iter().for_each(|s| p.hit(Item::Sheet(i as u32), s));
    }
    for k in 0..c.pins.len() {
        sheet_pin(p, page, i, k);
    }
}
