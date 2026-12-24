//! Labels, and the pins of child sheets, which look like them.
//!
//! Ported from the Plot functions in KiCad's eeschema/sch_label.cpp and eeschema/sch_sheet_pin.cpp.
//! Copyright (C) Jean-Pierre Charras, jp.charras at wanadoo.fr
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::*;
use ecad_nets::{Item, Owner, Page};

use super::is_bus;
use crate::{
    geometry::Solid,
    schematic::painter::{LINE, Level, MIL, PEN, Painter, Shade},
};

/// How far a label is turned from one that runs to the left.
fn spin(l: &Label) -> f64 {
    match (l.angle == 0.0, l.style.h) {
        (true, HAlign::Right) => 0.0,
        (true, _) => 180.0,
        (false, HAlign::Right) => 90.0,
        (false, _) => -90.0,
    }
}

/// One label with its shape.
pub fn label(p: &mut Painter, page: &Page, i: usize) {
    let l = &page.sheet().labels[i];
    let item = Item::Label(i as u32);
    let usual = match l.kind {
        _ if is_bus(page, item) => Shade::Bus,
        LabelKind::Hierarchical(_) => Shade::Bus,
        LabelKind::Directive => Shade::Quiet,
        _ => Shade::Wire,
    };
    let words = page.shown(Owner::Label(i), &l.text);
    port(p, l, &words, l.kind, usual as u32, item);
    for f in l.properties.iter().filter(|f| f.text.visible) {
        let words = page.shown(Owner::Label(i), &f.text.text);
        let area = p.words(Shade::Quiet as u32, &words, f.text.at, f.text.angle, &f.text.style);
        area.into_iter().for_each(|a| p.hit(item, a));
    }
}

/// A label, or a pin of a child sheet.
fn port(p: &mut Painter, l: &Label, words: &str, kind: LabelKind, colour: u32, item: Item) {
    let upright = l.angle != 0.0;
    let pen = l.style.thickness.filter(|&t| t > 1).unwrap_or(PEN);
    let gap = l.style.size.1 * 15 / 100;
    let mut style = TextStyle {
        v: VAlign::Middle,
        ..l.style.clone()
    };
    let (outline, at) = match kind {
        LabelKind::Local => {
            style.v = VAlign::Bottom;
            (vec![], l.at - above(upright, gap + pen))
        }
        LabelKind::Global(shape) => {
            let (outline, along) = flag(l, words, shape);
            // A little lower than the middle, to make room for a bar over the text.
            let low = (l.style.size.1 as f64 * 0.0715) as Nm;
            (outline, place(l, -along, 0) + above(upright, low))
        }
        LabelKind::Hierarchical(shape) => (arrow(l, shape), place(l, -(gap + l.style.size.0), 0)),
        LabelKind::Directive => return directive(p, l, pen, colour, item),
    };
    p.strokes(LINE, colour, pen, &outline);
    let words = p.words(colour, words, at, l.angle, &style);
    let area = words.map_or(Rect::EMPTY, |s| s.bounds()).union(Rect::around(outline));
    if !area.is_empty() {
        p.hit(item, Solid::upright(&area));
    }
}

/// A place beside a label, as if it ran to the left.
fn place(l: &Label, x: Nm, y: Nm) -> Point {
    Point::new(x, y).rotated(spin(l)) + l.at
}

/// So far across the way a label runs.
fn above(upright: bool, by: Nm) -> Point {
    if upright { Point::new(by, 0) } else { Point::new(0, by) }
}

/// The outline of a global label, and how far in its text starts.
fn flag(l: &Label, words: &str, shape: PortShape) -> (Vec<Point>, Nm) {
    let high = l.style.size.1;
    let margin = high * 3 / 8;
    let half = high / 2 + margin;
    // Room for a line as thick as suits the letters, however thick it is drawn.
    let usual = high / if l.style.bold { 5 } else { 8 };
    let thick = l.style.thickness.filter(|&t| t > 1).unwrap_or(usual);
    let wide = ecad_text::width(words, &l.style) as Nm + 4 * thick + 2 * margin + 300;
    let y = half + thick + 300;
    let (near, far) = match shape {
        PortShape::Input => (half, 0),
        PortShape::Output => (0, half),
        PortShape::Bidirectional | PortShape::TriState => (half, half),
        PortShape::Passive => (0, 0),
    };
    let x = -near;
    let corners = [
        (0, 0),
        (x, -y),
        (x - wide, -y),
        (x - wide - far, 0),
        (x - wide, y),
        (x, y),
        (0, 0),
    ];
    let along = margin + if near > 0 { high * 3 / 4 } else { 0 };
    (corners.map(|(x, y)| place(l, x, y)).to_vec(), along)
}

/// The small shape at the end of a hierarchical label.
fn arrow(l: &Label, shape: PortShape) -> Vec<Point> {
    let corners: &[(Nm, Nm)] = match shape {
        PortShape::Input => &[(0, 0), (-1, -1), (-2, -1), (-2, 1), (-1, 1), (0, 0)],
        PortShape::Output => &[(-2, 0), (-1, 1), (0, 1), (0, -1), (-1, -1), (-2, 0)],
        PortShape::Passive => &[(0, -1), (-2, -1), (-2, 1), (0, 1), (0, -1)],
        PortShape::Bidirectional | PortShape::TriState => &[(0, 0), (-1, -1), (-2, 0), (-1, 1), (0, 0)],
    };
    let half = l.style.size.1 / 2;
    corners.iter().map(|&(x, y)| place(l, x * half, y * half)).collect()
}

// shortcut: every flag is KiCad's usual ring on a stick, draw the others once the model has their shape and length
fn directive(p: &mut Painter, l: &Label, pen: Nm, colour: u32, item: Item) {
    let (long, r) = (100 * MIL, 20 * MIL);
    p.strokes(LINE, colour, pen, &[place(l, 0, 0), place(l, 0, long - r)]);
    let (c, off) = (place(l, 0, long), Point::new(r, 0));
    let ring = Arc3 {
        start: c + off,
        mid: c - off,
        end: c + off,
    };
    p.add(Level::Line, LINE, colour, 0, &Solid::arc(&ring, pen as f64 / 2.0));
    let area = Rect::around([place(l, -r, 0), place(l, r, long + r)]);
    p.hit(item, Solid::upright(&area));
}

/// A pin of a child sheet, given by the place of the child and its own among the pins.
pub fn sheet_pin(p: &mut Painter, page: &Page, i: usize, k: usize) {
    let pin = &page.sheet().children[i].pins[k];
    let item = Item::SheetPin(i as u32, k as u32);
    let usual = if is_bus(page, item) { Shade::Bus } else { Shade::Quiet };
    let shape = match pin.kind {
        LabelKind::Hierarchical(s) | LabelKind::Global(s) => s,
        _ => PortShape::Passive,
    };
    // What goes into the child comes out of its pin.
    let shape = match shape {
        PortShape::Input => PortShape::Output,
        PortShape::Output => PortShape::Input,
        s => s,
    };
    let words = page.shown(Owner::Child(i), &pin.text);
    port(p, pin, &words, LabelKind::Hierarchical(shape), usual as u32, item);
}
