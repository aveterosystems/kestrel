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
    wires::band,
    words::boxed,
};
use crate::{
    geometry::{self, Solid},
    schematic::painter::{FADED, LINE, Level, MIL, PEN, Painter, Shade},
};

/// One symbol with its pins and fields.
pub fn symbol(p: &mut Painter, page: &Page, i: usize) {
    let sheet = page.sheet();
    let symbol = &sheet.symbols[i];
    let one = One {
        page,
        i,
        symbol,
        def: symbol.def.and_then(|d| sheet.library.get(d)).map(|d| &**d),
        faded: if symbol.do_not_fit { FADED } else { 0 },
        of_net: p.signs.colours.get(&Item::Symbol(i as u32)).copied(),
    };
    let body = one.body(p);
    let whole = body.union(one.pins(p));
    one.fields(p);
    // Something without a drawing is still there, at its place.
    let area = [body, whole].into_iter().find(|r| !r.is_empty());
    let area = area.unwrap_or(Rect::around([symbol.place.at]).grown(50 * MIL));
    p.hit(Item::Symbol(i as u32), Solid::upright(&area));
    if symbol.do_not_fit && !body.is_empty() {
        cross(p, body, whole);
    }
}

struct One<'a> {
    page: &'a Page<'a>,
    /// Its place on the sheet's list of symbols.
    i: usize,
    symbol: &'a Symbol,
    def: Option<&'a SymbolDef>,
    /// What to add to colours, as for a part that is not fitted.
    faded: u32,
    /// The colour of its net, for one that names a net with one.
    of_net: Option<u32>,
}

impl One<'_> {
    /// The colour of its lines.
    fn line(&self) -> u32 {
        self.of_net.unwrap_or(Shade::Line as u32) | self.faded
    }

    fn unit(&self) -> u32 {
        self.page.unit(self.symbol)
    }

    /// Its shapes and texts. Gives the area of the shapes.
    fn body(&self, p: &mut Painter) -> Rect {
        let go = |q: Point| self.symbol.apply(q);
        let mut body = Rect::EMPTY;
        for unit in bodies(self.page.sheet(), self.symbol, self.unit()) {
            for drawn in &unit.shapes {
                let solids = shape(p, drawn, go, self.of_net.unwrap_or(Shade::Line as u32), self.faded);
                body = solids.iter().fold(body, |r, s| r.union(s.bounds()));
            }
            for text in unit.texts.iter().filter(|t| t.visible) {
                self.text(p, text);
            }
        }
        body
    }

    /// A text of the drawing. It turns with the symbol but always reads from the left or from below.
    fn text(&self, p: &mut Painter, t: &SchText) {
        let go = |q: Point| self.symbol.apply(q);
        let words = self.page.shown(Owner::Symbol(self.i), &t.text);
        let colour = self.line();
        let (angle, style) = self.turned(t);
        match t.boxed {
            Some((w, h)) => {
                let area = Rect::around([go(t.at), go(t.at + Point::new(w, h))]);
                let turned = SchText { angle, ..t.clone() };
                boxed(p, colour, &words, &turned, area, t.style.size.1 * 4 / 5);
            }
            None => {
                p.words(colour, &words, go(t.at), angle, &style);
            }
        }
    }

    /// The angle of a text on the sheet, and its style with the sides it is held at changed to match.
    fn turned(&self, t: &SchText) -> (f64, TextStyle) {
        // Which way the symbol's own axes run on the sheet.
        let axis = |x, y| self.symbol.apply(Point::new(x, y)) - self.symbol.place.at;
        let (right, down) = (axis(1, 0), axis(0, 1));
        let level = t.angle.rem_euclid(180.0) == 0.0;
        let flat = (right.x != 0) == level;
        let back = match (level, flat) {
            (true, true) => right.x < 0,
            (true, false) => right.y > 0,
            (false, true) => down.x > 0,
            (false, false) => down.y < 0,
        };
        let mut style = t.style.clone();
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
        (if flat { 0.0 } else { 90.0 }, style)
    }

    /// Its pins. Gives the area they take.
    fn pins(&self, p: &mut Painter) -> Rect {
        let mut area = Rect::EMPTY;
        let all = pins(self.page.sheet(), self.symbol, self.unit());
        for (k, pin) in all.enumerate() {
            let (from, to) = pin_ends(self.symbol, pin);
            // The circle that shows an open end is part of a pin.
            area = area.union(Rect::around([from, to]).grown(15 * MIL));
            // A hidden pin still joins things, but nothing shows where to click it.
            if pin.visible {
                let item = Item::Pin(self.i as u32, k as u32);
                let plotted = p.signs.colours.get(&item).map(|colour| colour | self.faded);
                band(p, item, &[ShapeKind::Line { start: from, end: to }], PEN);
                pin_lines(p, pin, from, to, plotted.unwrap_or(self.line()));
                if let Some(def) = self.def {
                    pin_words(p, def, pin, from, to, self.faded);
                }
                p.hit(item, Solid::Line { a: from, b: to, r: 0.0 });
            }
        }
        area
    }

    fn fields(&self, p: &mut Painter) {
        let power = self.def.is_some_and(|d| d.power);
        let shown = self.symbol.properties.iter().enumerate();
        for (k, field) in shown.filter(|(_, f)| f.text.visible) {
            let t = &field.text;
            let words: Cow<str> = match &*field.name {
                "Reference" => self.page.full_reference(self.symbol).into(),
                _ => self.page.shown(Owner::Symbol(self.i), &t.text),
            };
            let colour = match &*field.name {
                "Reference" => Shade::Ink as u32,
                "Value" if power => self.of_net.unwrap_or(Shade::Ink as u32),
                _ => Shade::Quiet as u32,
            };
            if let Some(area) = p.words(colour | self.faded, &words, t.at, t.angle, &t.style) {
                p.hit(Item::Field(self.i as u32, k as u32), area);
            }
        }
    }
}

/// The red cross over a part that is not fitted, which reaches part of the way over its pins.
fn cross(p: &mut Painter, body: Rect, whole: Rect) {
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
    let lines = [(a, c), (b, d)].map(|(a, b)| Solid::Line { a, b, r });
    p.add(Level::Cross, LINE, Shade::Error as u32, 0, &lines);
}
