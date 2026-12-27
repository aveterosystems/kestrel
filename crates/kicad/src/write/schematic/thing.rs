//! What is on a sheet, by its place in the file.

use std::collections::HashMap;

use ecad_model::*;

/// One item of a sheet's file.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Thing<'a> {
    Symbol(&'a Symbol),
    Wire(&'a Wire),
    Junction(&'a Junction),
    NoConnect(Point),
    BusEntry((Point, Point)),
    Label(&'a Label),
    Child(&'a ChildSheet),
    Drawing(Drawing<'a>),
    Picture(&'a Picture),
}

/// What the model has of one drawn item: a table is many lines and texts, and a text box a box and a text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Drawing<'a> {
    pub shapes: Vec<&'a SchShape>,
    pub texts: Vec<&'a SchText>,
    /// The outline of an area with rules of its own.
    pub is_area: bool,
}

impl Drawing<'_> {
    /// How far this moved to become `new`, when that is all that changed.
    pub fn moved_to(&self, new: &Self) -> Option<Point> {
        let line = |d: &Self| match d.shapes.first()?.kind {
            ShapeKind::Line { start, .. } => Some(start),
            ShapeKind::Rect { a, .. } => Some(a),
            _ => None,
        };
        let place = |d: &Self| line(d).or_else(|| Some(d.texts.first()?.at));
        let by = place(new)? - place(self)?;
        // A copy has the number of its own.
        let shape = |s: &&SchShape, by: Point| {
            let mut s = SchShape {
                src: None,
                ..(*s).clone()
            };
            s.kind.each_point(|p| *p = *p + by);
            s
        };
        let text = |t: &&SchText, by: Point| SchText {
            at: t.at + by,
            src: None,
            ..(*t).clone()
        };
        let here = Point::ZERO;
        let same_shapes = self
            .shapes
            .iter()
            .map(|s| shape(s, by))
            .eq(new.shapes.iter().map(|s| shape(s, here)));
        let same_texts = self
            .texts
            .iter()
            .map(|t| text(t, by))
            .eq(new.texts.iter().map(|t| text(t, here)));
        (same_shapes && same_texts).then_some(by)
    }
}

/// Everything on a sheet that has a `src`.
pub(super) struct Things<'a> {
    pub by_src: HashMap<u32, Thing<'a>>,
    pub order: Vec<u32>,
    /// Whether something has no `src`, so that it cannot be told what became of it.
    pub has_unnumbered: bool,
}

impl<'a> Things<'a> {
    pub fn on(sheet: &'a Sheet) -> Self {
        let mut all = Self {
            by_src: HashMap::new(),
            order: Vec::new(),
            has_unnumbered: false,
        };
        sheet.symbols.iter().for_each(|s| all.add(s.src, Thing::Symbol(s)));
        sheet.wires.iter().for_each(|w| all.add(w.src, Thing::Wire(w)));
        sheet.junctions.iter().for_each(|j| all.add(j.src, Thing::Junction(j)));
        let source = |sources: &[Source], n: usize| sources.get(n).copied().flatten();
        for (n, &at) in sheet.no_connects.iter().enumerate() {
            all.add(source(&sheet.no_connect_sources, n), Thing::NoConnect(at));
        }
        for (n, &ends) in sheet.bus_entries.iter().enumerate() {
            all.add(source(&sheet.bus_entry_sources, n), Thing::BusEntry(ends));
        }
        sheet.labels.iter().for_each(|l| all.add(l.src, Thing::Label(l)));
        sheet.children.iter().for_each(|c| all.add(c.src, Thing::Child(c)));
        for (n, shape) in sheet.shapes.iter().enumerate() {
            if let Some(drawing) = all.drawing(shape.src) {
                drawing.shapes.push(shape);
                drawing.is_area |= sheet.rule_areas.contains(&(n as u32));
            }
        }
        sheet.pictures.iter().for_each(|p| all.add(p.src, Thing::Picture(p)));
        for text in sheet.texts.iter() {
            if let Some(drawing) = all.drawing(text.src) {
                drawing.texts.push(text);
            }
        }
        all
    }

    fn add(&mut self, src: Source, thing: Thing<'a>) {
        let Some(src) = src else {
            self.has_unnumbered = true;
            return;
        };
        self.order.push(src);
        self.by_src.insert(src, thing);
    }

    fn drawing(&mut self, src: Source) -> Option<&mut Drawing<'a>> {
        if src.is_none_or(|src| !self.by_src.contains_key(&src)) {
            self.add(src, Thing::Drawing(Drawing::default()));
        }
        match self.by_src.get_mut(&src?)? {
            Thing::Drawing(drawing) => Some(drawing),
            _ => None,
        }
    }
}
