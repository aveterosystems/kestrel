//! Moving, turning and mirroring what is on a sheet.
//!
//! How each kind of thing turns is ported from KiCad's `eeschema/sch_symbol.cpp`, `sch_label.cpp`,
//! `sch_sheet_pin.cpp`, `sch_text.cpp` and `sch_textbox.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashMap;

use ecad_model::*;
use ecad_picture::{Turn, turned};

use super::item::Picked;
use super::work::Work;

/// What is done to things, all of them alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Motion {
    Shift(Point),
    /// A quarter turn anticlockwise.
    Turn(Point),
    /// Left and right change places.
    Flip(Point),
    /// Top and bottom change places.
    Topple(Point),
}

impl Motion {
    pub fn place(self, p: Point) -> Point {
        match self {
            Self::Shift(by) => p + by,
            Self::Turn(about) => (p - about).rotated(90.0) + about,
            Self::Flip(about) => Point::new(2 * about.x - p.x, p.y),
            Self::Topple(about) => Point::new(p.x, 2 * about.y - p.y),
        }
    }

    /// The same about another place.
    pub fn about(self, about: Point) -> Self {
        match self {
            Self::Shift(by) => Self::Shift(by),
            Self::Turn(_) => Self::Turn(about),
            Self::Flip(_) => Self::Flip(about),
            Self::Topple(_) => Self::Topple(about),
        }
    }

    fn symbol(self, symbol: &mut Symbol) {
        let old = symbol.clone();
        let (angle, mirror) = (old.place.angle, old.mirror);
        (symbol.place.angle, symbol.mirror) = match (self, mirror) {
            (Self::Shift(_), _) => (angle, mirror),
            (Self::Turn(_), Mirror::None) => (angle + 90.0, mirror),
            (Self::Turn(_), _) => (angle - 90.0, mirror),
            (Self::Flip(_), Mirror::None) => (angle, Mirror::Y),
            (Self::Topple(_), Mirror::None) => (angle, Mirror::X),
            (Self::Flip(_), Mirror::Y) | (Self::Topple(_), Mirror::X) => (angle, Mirror::None),
            (Self::Flip(_), Mirror::X) | (Self::Topple(_), Mirror::Y) => (angle + 180.0, Mirror::None),
        };
        symbol.place.angle = symbol.place.angle.rem_euclid(360.0);
        symbol.place.at = self.place(old.place.at);
        let turned = symbol.clone();
        for field in &mut symbol.properties {
            let text = &mut field.text;
            let look = (text.angle, text.style.h, text.style.v);
            (text.angle, text.style.h, text.style.v) = turned.field_on_sheet(old.field_in_symbol(look));
            text.at = self.place(text.at);
        }
    }

    /// Turns a text about its own place, so that it still reads from below or from the right.
    fn look(self, angle: &mut f64, h: &mut HAlign) {
        let level = angle.rem_euclid(180.0) == 0.0;
        let turned = match h {
            HAlign::Left => HAlign::Right,
            HAlign::Centre => HAlign::Centre,
            HAlign::Right => HAlign::Left,
        };
        match self {
            Self::Shift(_) => {}
            Self::Turn(_) if level => *angle = 90.0,
            Self::Turn(_) => (*angle, *h) = (0.0, turned),
            Self::Flip(_) if level => *h = turned,
            Self::Topple(_) if !level => *h = turned,
            Self::Flip(_) | Self::Topple(_) => {}
        }
    }

    fn label(self, label: &mut Label) {
        label.at = self.place(label.at);
        self.look(&mut label.angle, &mut label.style.h);
        for field in &mut label.properties {
            self.text(&mut field.text);
        }
    }

    fn text(self, text: &mut SchText) {
        let Some((wide, high)) = text.boxed else {
            text.at = self.place(text.at);
            self.look(&mut text.angle, &mut text.style.h);
            return;
        };
        let corners = [text.at, text.at + Point::new(wide, high)].map(|p| self.place(p));
        let around = Rect::around(corners);
        text.at = around.min;
        text.boxed = Some((around.max.x - around.min.x, around.max.y - around.min.y));
        if matches!(self, Self::Turn(_)) {
            text.angle = if text.angle == 0.0 { 90.0 } else { 0.0 };
        }
    }

    fn shape(self, shape: &mut SchShape) {
        shape.kind.each_point(|p| *p = self.place(*p));
        if let (ShapeKind::Rect { a, b, .. }, false) = (&mut shape.kind, matches!(self, Self::Shift(_))) {
            let around = Rect::around([*a, *b]);
            (*a, *b) = (around.min, around.max);
        }
    }

    /// A damaged picture is moved and stays as it is.
    fn picture(self, picture: &mut Picture) {
        picture.at = self.place(picture.at);
        let turn = match self {
            Self::Shift(_) => return,
            Self::Turn(_) => Turn::Left,
            Self::Flip(_) => Turn::Flip,
            Self::Topple(_) => Turn::Topple,
        };
        if let Some(new) = turned(&picture.file, turn) {
            // The new file may have other pixels for an inch, and the picture stays as large as it was.
            picture.scale *= f64::from(new.dots_per_inch) / f64::from(picture.file.dots_per_inch);
            picture.file = new;
        }
    }

    fn child(self, child: &mut ChildSheet) {
        let corner = child.at;
        let corners = [child.at, child.at + Point::new(child.size.0, child.size.1)].map(|p| self.place(p));
        let around = Rect::around(corners);
        child.at = around.min;
        child.size = (around.max.x - around.min.x, around.max.y - around.min.y);
        child.pins.iter_mut().for_each(|pin| self.label(pin));
        // Its fields stay readable, and at the corner they stood at.
        for field in &mut child.properties {
            field.text.at = field.text.at + (child.at - corner);
        }
    }
}

/// Moves the chosen things. Tables are only shifted, so that turning them takes them to the right place but
/// leaves them upright.
pub(super) fn carry(work: &mut Work, picked: &Picked, motion: Motion) {
    let tables = tables(work, picked, motion);
    work.symbols
        .iter_mut()
        .filter(|s| picked.has(s.src))
        .for_each(|s| motion.symbol(s));
    work.labels
        .iter_mut()
        .filter(|l| picked.has(l.src))
        .for_each(|l| motion.label(l));
    work.children
        .iter_mut()
        .filter(|c| picked.has(c.src))
        .for_each(|c| motion.child(c));
    work.junctions
        .iter_mut()
        .filter(|j| picked.has(j.src))
        .for_each(|j| j.at = motion.place(j.at));
    work.crosses
        .iter_mut()
        .filter(|c| picked.has(c.src))
        .for_each(|c| c.at = motion.place(c.at));
    for wire in work.wires.iter_mut().filter(|w| picked.has(w.src)) {
        (wire.start, wire.end) = (motion.place(wire.start), motion.place(wire.end));
    }
    for entry in work.entries.iter_mut().filter(|e| picked.has(e.src)) {
        (entry.from, entry.to) = (motion.place(entry.from), motion.place(entry.to));
    }
    let of_table = |src: Source| tables.get(&src?).map(|by| Motion::Shift(*by));
    for shape in work.shapes.iter_mut().filter(|s| picked.has(s.src)) {
        of_table(shape.src).unwrap_or(motion).shape(shape);
    }
    for text in work.texts.iter_mut().filter(|t| picked.has(t.src)) {
        of_table(text.src).unwrap_or(motion).text(text);
    }
    for picture in work.pictures.iter_mut().filter(|p| picked.has(p.src)) {
        motion.picture(picture);
    }
    for &(symbol, n) in &picked.fields {
        let symbol = work.symbols.iter_mut().find(|s| s.src == Some(symbol));
        if let Some(field) = symbol.and_then(|s| s.properties.get_mut(n)) {
            motion.text(&mut field.text);
        }
    }
    for &(child, n) in &picked.pins {
        if let Some(child) = work.children.iter_mut().find(|c| c.src == Some(child)) {
            carry_pin(child, n, motion);
        }
    }
}

/// How far each chosen table goes: the middle of it moves like everything else.
fn tables(work: &Work, picked: &Picked, motion: Motion) -> HashMap<u32, Point> {
    let mut cells: HashMap<u32, Rect> = HashMap::new();
    let texts = work.texts.iter().filter(|t| picked.has(t.src));
    for text in texts.filter(|t| t.src.is_some_and(|src| work.is_table(src))) {
        let (wide, high) = text.boxed.unwrap_or_default();
        let around = cells.entry(text.src.unwrap_or_default()).or_insert(Rect::EMPTY);
        *around = around.union(Rect::around([text.at, text.at + Point::new(wide, high)]));
    }
    let middle = |r: Rect| Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2);
    let shift = |r: Rect| motion.place(middle(r)) - middle(r);
    cells.into_iter().map(|(src, r)| (src, shift(r))).collect()
}

/// Moves a pin of a child sheet along the edge of its box.
fn carry_pin(child: &mut ChildSheet, n: usize, motion: Motion) {
    let middle = child.at + Point::new(child.size.0 / 2, child.size.1 / 2);
    let motion = motion.about(middle);
    let (at, size) = (child.at, child.size);
    if let Some(pin) = child.pins.get_mut(n) {
        let place = motion.place(pin.at);
        put_on_edge(pin, place, at, size);
    }
}

/// Puts a pin on the edge of a box that is nearest to a place.
pub(super) fn put_on_edge(pin: &mut Label, place: Point, at: Point, (wide, high): (Nm, Nm)) {
    let (left, right, top, bottom) = (at.x, at.x + wide, at.y, at.y + high);
    let inside = Point::new(
        place.x.clamp(left, right.max(left)),
        place.y.clamp(top, bottom.max(top)),
    );
    let edges = [
        (Point::new(left, inside.y), 0.0, HAlign::Left),
        (Point::new(right, inside.y), 0.0, HAlign::Right),
        (Point::new(inside.x, top), 90.0, HAlign::Right),
        (Point::new(inside.x, bottom), 90.0, HAlign::Left),
    ];
    let nearest = edges.into_iter().min_by_key(|(p, ..)| p.distance(place) as Nm);
    if let Some((to, angle, h)) = nearest {
        let by = to - pin.at;
        (pin.at, pin.angle, pin.style.h) = (to, angle, h);
        pin.properties.iter_mut().for_each(|f| f.text.at = f.text.at + by);
    }
}
