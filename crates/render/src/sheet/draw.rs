//! What everything on a sheet looks like, as plain solids in named colours.
//!
//! Ported from the Plot functions in KiCad's eeschema/sch_pin.cpp, sch_label.cpp, sch_symbol.cpp,
//! sch_sheet.cpp, sch_sheet_pin.cpp, sch_text.cpp, sch_textbox.cpp, sch_shape.cpp and sch_field.cpp,
//! and FONT::LinebreakText in common/font/font.cpp.
//! Copyright (C) Jean-Pierre Charras, jp.charras at wanadoo.fr
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::{borrow::Cow, ops::Range};

use ecad_model::*;
use ecad_nets::{Item, Owner, Page, bodies, pins};

use crate::{
    geometry::{self, Solid},
    mesh::{self, Local, Vertex, local},
    scene::{Class, Ink, Prim, extent},
    text,
};

pub const MIL: Nm = 25_400;
/// The usual width of lines and letters.
const PEN: Nm = 6 * MIL;
/// The space between a pin and its number or name, as in KiCad's window. Its drawings leave 4 mils less before 10.0.9.
const PIN_GAP: Nm = 8 * MIL + PEN;

/// The usual radius of the marks on a pin.
const PIN_MARK: Nm = 25 * MIL;

/// How thin each kind of line may get on screen. The renderer fills in how many pixels each stands for.
pub const WIRE: Class = Class::Track;
pub const LINE: Class = Class::Graphic;
pub const LETTER: Class = Class::Pad;
pub const FRAME: Class = Class::Outline;

/// Places in the shader's palette.
#[derive(Clone, Copy, PartialEq)]
#[repr(u32)]
pub enum Shade {
    Frame,
    Zone,
    Quiet,
    Ink,
    Graphic,
    Line,
    Body,
    Wire,
    Bus,
    Error,
    Gold,
}

/// Half way to the ground, for parts that are not fitted.
const FADED: u32 = 1 << 29;

/// A colour from the file, as the shader takes it apart. `fill` is for areas with writing on them.
fn own([r, g, b, a]: [u8; 4], fill: bool) -> u32 {
    1 << 31 | u32::from(fill) << 30 | u32::from(a >> 3) << 24 | u32::from_be_bytes([0, r, g, b])
}

/// What lies over what.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Frame,
    Fill,
    Line,
    Dot,
    Letters,
    Cross,
}

/// Things drawn together, so that a frame can skip what is out of view: triangles, then solids over them.
#[derive(Clone, Debug)]
pub struct Step {
    pub indices: Range<u32>,
    pub inks: Range<u32>,
    pub min: Local,
    pub max: Local,
    /// The largest fading size in it. Zero if anything in it never fades.
    pub size: f32,
    /// When the light gets to its triangles.
    pub far: u32,
}

/// Lists for the graphics card.
#[derive(Debug, Default)]
pub struct Drawing {
    pub inks: Vec<Ink>,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub steps: Vec<Step>,
}

/// Collects what is drawn, and where each item can be clicked.
pub struct Painter {
    pub origin: Point,
    drawing: Drawing,
    levels: Vec<Level>,
    pub hits: Vec<(Item, Solid)>,
    /// How far the light has to come to what is drawn next.
    pub far: u32,
    /// Draws everything but the inside of bodies in gold.
    pub lit: bool,
}

impl Painter {
    pub fn new(origin: Point) -> Self {
        Self {
            origin,
            drawing: Drawing::default(),
            levels: vec![],
            hits: vec![],
            far: 0,
            lit: false,
        }
    }

    /// `size` is that of the text a line is part of, or zero for what never fades.
    pub fn add(&mut self, level: Level, class: Class, colour: u32, size: Nm, solids: &[Solid]) {
        let gold = self.lit && colour != Shade::Body as u32;
        let colour = if gold { Shade::Gold as u32 } else { colour };
        let out = &mut self.drawing;
        let (first, corners) = (out.inks.len() as u32, out.indices.len() as u32);
        let mask = self.far | self.far << 16;
        for s in solids {
            if let Solid::Poly(rings) = s {
                let ring = |r: &Vec<Point>| r.iter().map(|&p| local(p, self.origin)).collect();
                let rings: Vec<_> = rings.iter().map(ring).collect();
                for m in mesh::fill(&rings, &[], colour, &[0.0]) {
                    let v = out.vertices.len() as u32;
                    out.vertices.extend(m.vertices);
                    out.indices.extend(m.indices.iter().map(|i| i + v));
                    out.inks.extend(m.edges.iter().map(|e| Ink {
                        prim: Prim {
                            mask,
                            ..Prim::edge(e, class, 0)
                        },
                        colour,
                        ..Default::default()
                    }));
                }
            } else {
                out.inks.extend(Prim::new(s, class, 0, self.origin).map(|prim| Ink {
                    prim: Prim {
                        mask,
                        e: if size > 0 { size as f32 } else { prim.e },
                        ..prim
                    },
                    colour,
                    ..Default::default()
                }));
            }
        }
        let bounds = solids.iter().fold(Rect::EMPTY, |r, s| r.union(s.bounds()));
        if !bounds.is_empty() {
            self.levels.push(level);
            out.steps.push(Step {
                indices: corners..out.indices.len() as u32,
                inks: first..out.inks.len() as u32,
                min: local(bounds.min, self.origin),
                max: local(bounds.max, self.origin),
                size: size as f32,
                far: self.far,
            });
        }
    }

    pub fn hit(&mut self, item: Item, solid: Solid) {
        self.hits.push((item, solid));
    }

    /// Puts things in the order they are drawn, with neighbours together.
    pub fn finish(self) -> (Drawing, Vec<(Item, Solid)>) {
        const MOST: u32 = 256;
        let old = self.drawing;
        // Squares of about 17 mm, numbered so that those close together mostly have close numbers.
        let square = |s: &Step| {
            let [x, y] = [0, 1].map(|i| (s.min[i] >> 24) + 64);
            (0..8).fold(0, |n, i| n | (x >> i & 1) << (2 * i) | (y >> i & 1) << (2 * i + 1))
        };
        let mut order: Vec<_> = (0..old.steps.len())
            .map(|i| {
                let near = if self.levels[i] == Level::Fill {
                    0
                } else {
                    square(&old.steps[i])
                };
                (self.levels[i], near, i)
            })
            .collect();
        order.sort_unstable();
        let mut inks = Vec::with_capacity(old.inks.len());
        let mut steps: Vec<Step> = vec![];
        let mut last = None;
        for (level, _, i) in order {
            let s = &old.steps[i];
            let first = inks.len() as u32;
            inks.extend_from_slice(&old.inks[s.inks.start as usize..s.inks.end as usize]);
            let run = first..inks.len() as u32;
            match steps.last_mut() {
                Some(l) if s.indices.is_empty() && last == Some(level) && run.end - l.inks.start < MOST => {
                    l.inks.end = run.end;
                    for i in 0..2 {
                        l.min[i] = l.min[i].min(s.min[i]);
                        l.max[i] = l.max[i].max(s.max[i]);
                    }
                    l.size = if l.size == 0.0 || s.size == 0.0 {
                        0.0
                    } else {
                        l.size.max(s.size)
                    };
                }
                _ => steps.push(Step { inks: run, ..s.clone() }),
            }
            last = Some(level);
        }
        (Drawing { inks, steps, ..old }, self.hits)
    }

    /// Writes a text, and gives the box around it.
    pub fn words(&mut self, colour: u32, text: &str, at: Point, angle: f64, style: &TextStyle) -> Option<Solid> {
        // shortcut: text in an outline font is drawn in KiCad's own, load the font once the model carries its outlines
        let (w, h) = (style.size.0.abs(), style.size.1.abs());
        let usual = if style.bold { w / 5 } else { PEN };
        let style = TextStyle {
            size: (w, h),
            thickness: Some(style.thickness.filter(|&t| t > 1).unwrap_or(usual)),
            ..style.clone()
        };
        let r = text::pen(&style) as f64 / 2.0;
        let strokes = text::strokes(text, &style);
        let place = |[x, y]: [f64; 2]| Point::new(x.round() as Nm, y.round() as Nm).rotated(angle) + at;
        let line = |a, b| Solid::Line {
            a: place(a),
            b: place(b),
            r,
        };
        let solids: Vec<_> = strokes
            .iter()
            .flat_map(|s| {
                let dot = (s.len() == 1).then(|| line(s[0], s[0]));
                s.windows(2).map(|p| line(p[0], p[1])).chain(dot)
            })
            .collect();
        self.add(Level::Letters, LETTER, colour, h, &solids);
        let (min, max) = extent(&strokes)?;
        Some(Solid::Box {
            c: place([(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0]),
            half: ((max[0] - min[0]) / 2.0 + r, (max[1] - min[1]) / 2.0 + r),
            r: 0.0,
            angle,
        })
    }

    fn strokes(&mut self, class: Class, colour: u32, width: Nm, points: &[Point]) {
        let r = width as f64 / 2.0;
        let solids: Vec<_> = points.windows(2).map(|p| Solid::Line { a: p[0], b: p[1], r }).collect();
        self.add(Level::Line, class, colour, 0, &solids);
    }
}

fn plain(size: Nm, h: HAlign, v: VAlign) -> TextStyle {
    TextStyle {
        size: (size, size),
        thickness: Some(PEN),
        bold: false,
        italic: false,
        mirrored: false,
        h,
        v,
        face: None,
    }
}

/// Everything on one use of a sheet but its frame.
pub fn sheet(p: &mut Painter, page: &Page) {
    let sheet = page.sheet();
    for (i, s) in sheet.shapes.iter().enumerate() {
        let solids = shape(p, s, |p| p, Shade::Graphic as u32, 0);
        solids.into_iter().for_each(|s| p.hit(Item::Shape(i as u32), s));
    }
    for i in 0..sheet.children.len() {
        child(p, page, i);
    }
    for (i, w) in sheet.wires.iter().enumerate() {
        wire(p, w, i);
    }
    for (i, &(a, b)) in sheet.bus_entries.iter().enumerate() {
        p.strokes(WIRE, Shade::Wire as u32, PEN, &[a, b]);
        p.hit(Item::BusEntry(i as u32), Solid::Line { a, b, r: 0.0 });
    }
    for (i, j) in sheet.junctions.iter().enumerate() {
        let dot = junction(j);
        let on_bus = is_bus(page, Item::Junction(i as u32));
        let colour = if on_bus { Shade::Bus } else { Shade::Wire };
        p.add(Level::Dot, WIRE, colour as u32, 0, std::slice::from_ref(&dot));
        p.hit(Item::Junction(i as u32), dot);
    }
    for (i, &at) in sheet.no_connects.iter().enumerate() {
        let r = 24 * MIL;
        let ends = [(1, 1), (1, -1)].map(|(x, y)| Point::new(x * r, y * r));
        for d in ends {
            p.strokes(LINE, Shade::Quiet as u32, PEN, &[at - d, at + d]);
        }
        let half = (r as f64, r as f64);
        let area = Solid::Box {
            c: at,
            half,
            r: 0.0,
            angle: 0.0,
        };
        p.hit(Item::NoConnect(i as u32), area);
    }
    for i in 0..sheet.symbols.len() {
        symbol(p, page, i);
    }
    for i in 0..sheet.labels.len() {
        label(p, page, i);
    }
    for (i, t) in sheet.texts.iter().enumerate().filter(|(_, t)| t.visible) {
        let words = page.shown(Owner::Sheet, &t.text);
        let area = match t.boxed {
            Some(size) => {
                let area = Rect::around([t.at, t.at + Point::new(size.0, size.1)]);
                boxed(p, Shade::Quiet as u32, &words, t, area, t.style.size.1 * 3 / 4);
                Some(rect(&area))
            }
            None => p.words(
                Shade::Quiet as u32,
                &words,
                t.at - Point::new(0, 250_000),
                t.angle,
                &t.style,
            ),
        };
        area.into_iter().for_each(|a| p.hit(Item::Text(i as u32), a));
    }
}

pub fn rect(r: &Rect) -> Solid {
    Solid::Box {
        c: Point::new(r.min.x.midpoint(r.max.x), r.min.y.midpoint(r.max.y)),
        half: ((r.max.x - r.min.x) as f64 / 2.0, (r.max.y - r.min.y) as f64 / 2.0),
        r: 0.0,
        angle: 0.0,
    }
}

pub fn junction(j: &Junction) -> Solid {
    let d = if j.diameter > 0 { j.diameter } else { 36 * MIL };
    Solid::disc(j.at, d as f64 / 2.0)
}

fn is_bus(page: &Page, item: Item) -> bool {
    let bus = |n| page.nets.zip(n).is_some_and(|(nets, n)| !nets.members(n).is_empty());
    bus(page.nets.and_then(|n| n.net(page.instance, item)))
}

pub fn wire_width(w: &Wire) -> Nm {
    match w.kind {
        _ if w.width > 0 => w.width,
        WireKind::Wire => PEN,
        WireKind::Bus => 2 * PEN,
    }
}

fn wire(p: &mut Painter, w: &Wire, i: usize) {
    let usual = if w.kind == WireKind::Bus {
        Shade::Bus
    } else {
        Shade::Wire
    };
    let colour = w.colour.map_or(usual as u32, |c| own(c, false));
    let width = wire_width(w);
    let line = Shape {
        kind: ShapeKind::Line {
            start: w.start,
            end: w.end,
        },
        width,
        style: w.style,
        fill: Fill::None,
        layer: LayerId(0),
        net: NetId::NONE,
        src: None,
    };
    let mut solids = vec![];
    geometry::shape(&line, &Placement::default(), &mut solids);
    p.add(Level::Line, WIRE, colour, 0, &solids);
    let hit = Solid::Line {
        a: w.start,
        b: w.end,
        r: width as f64 / 2.0,
    };
    p.hit(Item::Wire(i as u32), hit);
}

/// Draws a shape after `go` has moved its points, and gives what of it can be clicked.
fn shape(p: &mut Painter, s: &SchShape, go: impl Fn(Point) -> Point, line: u32, faded: u32) -> Vec<Solid> {
    let turn = |a: &Arc3| Arc3 {
        start: go(a.start),
        mid: go(a.mid),
        end: go(a.end),
    };
    let kind = match &s.kind {
        ShapeKind::Line { start, end } => ShapeKind::Line {
            start: go(*start),
            end: go(*end),
        },
        ShapeKind::Arc(a) => ShapeKind::Arc(turn(a)),
        ShapeKind::Circle { centre, radius } => ShapeKind::Circle {
            centre: go(*centre),
            radius: *radius,
        },
        ShapeKind::Rect { a, b, radius } => ShapeKind::Rect {
            a: go(*a),
            b: go(*b),
            radius: *radius,
        },
        ShapeKind::Polygon(rings) => {
            ShapeKind::Polygon(rings.iter().map(|r| r.iter().map(|&p| go(p)).collect()).collect())
        }
        ShapeKind::Bezier(points) => ShapeKind::Bezier(points.map(&go)),
    };
    let colour = s.colour.map_or(line, |c| own(c, false)) | faded;
    let drawn = |kind: ShapeKind, width: Nm, style: LineStyle, fill: Fill| {
        let shape = Shape {
            kind,
            width,
            style,
            fill,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        };
        let mut out = vec![];
        geometry::shape(&shape, &Placement::default(), &mut out);
        out
    };
    let width = if s.width == 0 { PEN } else { s.width };
    let mut hits = vec![];
    let filled = match s.fill {
        SchFill::None => None,
        SchFill::Outline => Some((Level::Line, colour, Fill::Solid)),
        SchFill::Background => Some((Level::Fill, Shade::Body as u32 | faded, Fill::Solid)),
        SchFill::Colour(c) => Some((Level::Fill, own(c, true) | faded, Fill::Solid)),
        SchFill::Pattern(f) => Some((Level::Line, colour, f)),
    };
    if let Some((level, colour, fill)) = filled {
        let area = match &kind {
            // KiCad fills an arc as a slice of cake.
            ShapeKind::Arc(a) => {
                let mut ring = a.flatten(geometry::TOLERANCE);
                ring.extend(a.sweep().map(|s| Point::new(s.cx.round() as Nm, s.cy.round() as Nm)));
                ShapeKind::Polygon(vec![ring])
            }
            ShapeKind::Bezier(_) => {
                let ends = drawn(kind.clone(), 1, LineStyle::Solid, Fill::None).into_iter();
                let ring = ends.filter_map(|s| if let Solid::Line { a, .. } = s { Some(a) } else { None });
                ShapeKind::Polygon(vec![ring.collect()])
            }
            k => k.clone(),
        };
        let mut area = drawn(
            area,
            if fill == Fill::Solid { 0 } else { width },
            LineStyle::Solid,
            fill,
        );
        // Only the hatching itself. The outline comes below.
        area.retain(|s| fill != Fill::Solid || !matches!(s, Solid::Line { a, b, .. } if a != b));
        p.add(level, LINE, colour, 0, &area);
        hits.extend(area);
    }
    if s.width >= 0 {
        // A filled outline does not close itself, just as in KiCad.
        let lines = match kind {
            ShapeKind::Polygon(rings) => rings
                .iter()
                .flat_map(|r| r.windows(2))
                .map(|w| ShapeKind::Line { start: w[0], end: w[1] })
                .flat_map(|k| drawn(k, width, s.style, Fill::None))
                .collect(),
            k => drawn(k, width, s.style, Fill::None),
        };
        p.add(Level::Line, LINE, colour, 0, &lines);
        hits.extend(lines);
    }
    hits
}

/// Text inside a box, broken into lines that fit.
fn boxed(p: &mut Painter, colour: u32, words: &str, t: &SchText, area: Rect, margin: Nm) {
    let upright = t.angle.rem_euclid(180.0) == 90.0;
    let size = area.max - area.min;
    let room = if upright { size.y } else { size.x } - 2 * margin;
    let (l, r, top, bottom) = (
        area.min.x + margin,
        area.max.x - margin,
        area.min.y + margin,
        area.max.y - margin,
    );
    let mid = Point::new(area.min.x.midpoint(area.max.x), area.min.y.midpoint(area.max.y));
    let at = if upright {
        let y = match t.style.h {
            HAlign::Left => bottom,
            HAlign::Centre => mid.y,
            HAlign::Right => top,
        };
        let x = match t.style.v {
            VAlign::Top => l,
            VAlign::Middle => mid.x,
            VAlign::Bottom => r,
        };
        Point::new(x, y)
    } else {
        let x = match t.style.h {
            HAlign::Left => l,
            HAlign::Centre => mid.x,
            HAlign::Right => r,
        };
        let y = match t.style.v {
            VAlign::Top => top,
            VAlign::Middle => mid.y,
            VAlign::Bottom => bottom,
        };
        Point::new(x, y)
    };
    p.words(
        colour,
        &wrap(words, &t.style, room),
        at,
        if upright { 90.0 } else { 0.0 },
        &t.style,
    );
}

fn wrap(text: &str, style: &TextStyle, room: Nm) -> String {
    let room = (room - style.thickness.unwrap_or(PEN)) as f64;
    let mut out = String::new();
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let start = out.len();
        for word in line.split(' ') {
            let from = out[start..].rfind('\n').map_or(start, |n| start + n + 1);
            let first = out.len() == start;
            if !first && text::width(&format!("{} {word}", &out[from..]), style) > room {
                out.push('\n');
            } else if !first {
                out.push(' ');
            }
            out.push_str(word);
        }
    }
    out
}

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
    p.hit(Item::Symbol(i as u32), rect(&area));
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

/// Where a wire joins a pin, and where the pin meets the body.
pub fn pin_ends(s: &Symbol, pin: &PinDef) -> (Point, Point) {
    let to = pin.at + Point::new(pin.length, 0).rotated(pin.angle);
    (s.apply(pin.at), s.apply(to))
}

/// One step along a pin towards the body. A pin without a length still has a direction in the file, but no use for it.
fn towards(from: Point, to: Point) -> Point {
    let d = to - from;
    if d.x == 0 && d.y != 0 {
        Point::new(0, d.y.signum())
    } else {
        Point::new(if d.x < 0 { -1 } else { 1 }, 0)
    }
}

fn pin_lines(p: &mut Painter, pin: &PinDef, at: Point, end: Point, faded: u32) {
    let colour = Shade::Line as u32 | faded;
    let out = towards(end, at);
    // A place `along` the pin from the body, and `across` to its right or below it.
    let place = |along: Nm, across: Nm| {
        let side = if out.y == 0 { Point::new(0, 1) } else { Point::new(1, 0) };
        end + Point::new(out.x * along + side.x * across, out.y * along + side.y * across)
    };
    let mut lines: Vec<Vec<Point>> = vec![];
    let start = match pin.shape {
        PinShape::Inverted | PinShape::InvertedClock => {
            let c = place(PIN_MARK, 0);
            let off = Point::new(PIN_MARK, 0);
            let ring = Arc3 {
                start: c + off,
                mid: c - off,
                end: c + off,
            };
            p.add(Level::Line, LINE, colour, 0, &Solid::arc(&ring, PEN as f64 / 2.0));
            2 * PIN_MARK
        }
        PinShape::EdgeClockHigh => {
            lines.push(vec![place(0, PIN_MARK), place(2 * PIN_MARK, 0), place(0, -PIN_MARK)]);
            2 * PIN_MARK
        }
        _ => 0,
    };
    lines.push(vec![place(start, 0), at]);
    if matches!(
        pin.shape,
        PinShape::Clock | PinShape::InvertedClock | PinShape::ClockLow
    ) {
        lines.push(vec![place(0, PIN_MARK), place(-2 * PIN_MARK, 0), place(0, -PIN_MARK)]);
    }
    match pin.shape {
        PinShape::InputLow | PinShape::ClockLow => {
            lines.push(vec![place(2 * PIN_MARK, 0), place(2 * PIN_MARK, -2 * PIN_MARK), end]);
        }
        PinShape::OutputLow => lines.push(vec![place(0, -2 * PIN_MARK), place(2 * PIN_MARK, 0)]),
        PinShape::NonLogic => {
            for across in [PIN_MARK, -PIN_MARK] {
                lines.push(vec![place(-PIN_MARK, -across), place(PIN_MARK, across)]);
            }
        }
        _ => {}
    }
    if pin.kind == PinKind::NoConnect {
        for y in [15 * MIL, -15 * MIL] {
            let d = Point::new(15 * MIL, y);
            lines.push(vec![at - d, at + d]);
        }
    }
    for l in lines {
        p.strokes(LINE, colour, PEN, &l);
    }
}

fn pin_words(p: &mut Painter, def: &SymbolDef, pin: &PinDef, at: Point, end: Point, faded: u32) {
    let (ink, quiet) = (Shade::Ink as u32 | faded, Shade::Quiet as u32 | faded);
    let shown = |on: bool, text: &str, size: Nm| on && !text.is_empty() && text != "~" && size > 0;
    let name = shown(def.show_pin_names, &pin.name, pin.name_size);
    let number = shown(def.show_pin_numbers, &pin.number, pin.number_size);
    let way = towards(at, end);
    let (upright, angle) = (way.x == 0, if way.x == 0 { 90.0 } else { 0.0 });
    let mid = Point::new(at.x.midpoint(end.x), at.y.midpoint(end.y));
    // Above a level pin is to the left of one that stands.
    let above = |by: Nm| {
        if upright {
            mid - Point::new(by, 0)
        } else {
            mid - Point::new(0, by)
        }
    };
    let words = ecad_nets::unescape(&pin.name);
    let inside = def.pin_name_offset;
    if name && inside > 0 {
        let h = if way.x > 0 || way.y < 0 {
            HAlign::Left
        } else {
            HAlign::Right
        };
        let place = end + Point::new(way.x * inside, way.y * inside);
        p.words(ink, &words, place, angle, &plain(pin.name_size, h, VAlign::Middle));
    } else if name {
        let style = plain(pin.name_size, HAlign::Centre, VAlign::Bottom);
        p.words(ink, &words, above(PIN_GAP), angle, &style);
    }
    if number {
        let below = name && inside == 0;
        let (place, v) = if below {
            (above(-PIN_GAP), VAlign::Top)
        } else {
            (above(PIN_GAP), VAlign::Bottom)
        };
        pin_number(p, quiet, pin, place, angle, v);
    }
}

/// A pin's number, or several one above the other in brackets when they share the pin and are too many for a line.
fn pin_number(p: &mut Painter, colour: u32, pin: &PinDef, at: Point, angle: f64, v: VAlign) {
    let size = pin.number_size;
    let style = plain(size, HAlign::Centre, v);
    let long = |s: &str| text::width(s, &style) as Nm + 3 * (size / 8);
    let inner = pin.number.strip_prefix('[').and_then(|n| n.strip_suffix(']'));
    let list = inner.filter(|n| n.contains(',') && long(&pin.number) > pin.length.max(50 * MIL));
    let Some(list) = list else {
        p.words(colour, &pin.number, at, angle, &style);
        return;
    };
    let lines: Vec<&str> = list.split(',').map(str::trim).collect();
    let (pitch, n) = (size * 13 / 10, lines.len() as Nm);
    let first = match v {
        VAlign::Bottom => -(2 * n - 1) * pitch / 2,
        VAlign::Top => pitch / 2,
        VAlign::Middle => -(n - 1) * pitch / 2,
    };
    // Along the text, and down from one line to the next.
    let place = |x: Nm, y: Nm| Point::new(x, y).rotated(angle) + at;
    for (i, l) in lines.iter().enumerate() {
        let middle = plain(size, HAlign::Centre, VAlign::Middle);
        p.words(colour, l, place(0, first + i as Nm * pitch), angle, &middle);
    }
    let wide = lines.iter().map(|l| long(l)).max().unwrap_or(0) / 2 + size / 3;
    let (top, bottom) = (first - 2 * (size / 3), first + (n - 1) * pitch);
    for side in [-1, 1] {
        let x = |by: Nm| side * (wide + by);
        let mid = top.midpoint(bottom);
        let brace = [
            (0, top),
            (size / 6, top),
            (size / 3, mid),
            (size / 6, bottom),
            (0, bottom),
        ];
        let points = brace.map(|(by, y)| place(x(by), y));
        let r = PEN as f64 / 2.0;
        let lines: Vec<_> = points.windows(2).map(|w| Solid::Line { a: w[0], b: w[1], r }).collect();
        p.add(Level::Letters, LETTER, colour, size, &lines);
    }
}

/// How far a label is turned from one that runs to the left.
fn spin(l: &Label) -> f64 {
    match (l.angle == 0.0, l.style.h) {
        (true, HAlign::Right) => 0.0,
        (true, _) => 180.0,
        (false, HAlign::Right) => 90.0,
        (false, _) => -90.0,
    }
}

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
}

/// A label, or a pin of a child sheet.
fn port(p: &mut Painter, l: &Label, words: &str, kind: LabelKind, colour: u32, item: Item) {
    let turn = spin(l);
    let place = |x: Nm, y: Nm| Point::new(x, y).rotated(turn) + l.at;
    let high = l.style.size.1;
    let pen = l.style.thickness.filter(|&t| t > 1).unwrap_or(PEN);
    let gap = high * 15 / 100;
    let upright = l.angle != 0.0;
    let mut style = TextStyle {
        v: VAlign::Middle,
        ..l.style.clone()
    };
    let half = high / 2;
    let outline: Vec<(Nm, Nm)>;
    let at = match kind {
        LabelKind::Local => {
            style.v = VAlign::Bottom;
            outline = vec![];
            let by = gap + pen;
            l.at - if upright { Point::new(by, 0) } else { Point::new(0, by) }
        }
        LabelKind::Global(shape) => {
            let margin = high * 3 / 8;
            let half = half + margin;
            // Room for a line as thick as suits the letters, however thick it is drawn.
            let usual = high / if l.style.bold { 5 } else { 8 };
            let thick = l.style.thickness.filter(|&t| t > 1).unwrap_or(usual);
            let wide = text::width(words, &l.style) as Nm + 4 * thick + 2 * margin + 300;
            let y = half + thick + 300;
            let (near, far) = match shape {
                PortShape::Input => (half, 0),
                PortShape::Output => (0, half),
                PortShape::Bidirectional | PortShape::TriState => (half, half),
                PortShape::Passive => (0, 0),
            };
            let x = -near;
            outline = vec![
                (0, 0),
                (x, -y),
                (x - wide, -y),
                (x - wide - far, 0),
                (x - wide, y),
                (x, y),
                (0, 0),
            ];
            let along = margin + if near > 0 { high * 3 / 4 } else { 0 };
            // A little lower than the middle, to make room for a bar over the text.
            let low = (high as f64 * 0.0715) as Nm;
            place(-along, 0)
                + if upright {
                    Point::new(low, 0)
                } else {
                    Point::new(0, low)
                }
        }
        LabelKind::Hierarchical(shape) => {
            let corners: &[(Nm, Nm)] = match shape {
                PortShape::Input => &[(0, 0), (-1, -1), (-2, -1), (-2, 1), (-1, 1), (0, 0)],
                PortShape::Output => &[(-2, 0), (-1, 1), (0, 1), (0, -1), (-1, -1), (-2, 0)],
                PortShape::Passive => &[(0, -1), (-2, -1), (-2, 1), (0, 1), (0, -1)],
                PortShape::Bidirectional | PortShape::TriState => &[(0, 0), (-1, -1), (-2, 0), (-1, 1), (0, 0)],
            };
            outline = corners.iter().map(|&(x, y)| (x * half, y * half)).collect();
            place(-(gap + l.style.size.0), 0)
        }
        LabelKind::Directive => {
            // shortcut: every flag is KiCad's usual ring on a stick, draw the others once the model has their shape and length
            let (long, r) = (100 * MIL, 20 * MIL);
            p.strokes(LINE, colour, pen, &[place(0, 0), place(0, long - r)]);
            let (c, off) = (place(0, long), Point::new(r, 0));
            let ring = Arc3 {
                start: c + off,
                mid: c - off,
                end: c + off,
            };
            p.add(Level::Line, LINE, colour, 0, &Solid::arc(&ring, pen as f64 / 2.0));
            let area = Rect::around([place(-r, 0), place(r, long + r)]);
            p.hit(item, rect(&area));
            return;
        }
    };
    let points: Vec<_> = outline.iter().map(|&(x, y)| place(x, y)).collect();
    p.strokes(LINE, colour, pen, &points);
    let words = p
        .words(colour, words, at, l.angle, &style)
        .map_or(Rect::EMPTY, |s| s.bounds());
    let area = words.union(Rect::around(points));
    if !area.is_empty() {
        p.hit(item, rect(&area));
    }
}

/// A child sheet with its names and pins.
fn child(p: &mut Painter, page: &Page, i: usize) {
    let c = &page.sheet().children[i];
    let area = Rect::around([c.at, c.at + Point::new(c.size.0, c.size.1)]);
    let solid = rect(&area);
    p.add(Level::Fill, LINE, Shade::Body as u32, 0, std::slice::from_ref(&solid));
    let [a, b, d, e] = geometry::corners(&area);
    p.strokes(WIRE, Shade::Bus as u32, PEN, &[a, b, d, e, a]);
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

/// Width and height of a page such as `A4`, `A4 portrait` or `User 200 100`.
/// From common/page_info.cpp.
pub fn paper(name: &str) -> (Nm, Nm) {
    let mut words = name.split_whitespace();
    let inch = |w: f64, h: f64| (w * 25.4, h * 25.4);
    let (w, h) = match words.next().unwrap_or("") {
        "User" => {
            let mut side = || {
                words
                    .next()
                    .and_then(|w| w.parse::<f64>().ok())
                    .filter(|w| w.is_finite())
            };
            let (w, h) = (side().unwrap_or(297.0), side().unwrap_or(210.0));
            (w.clamp(1.0, 5000.0), h.clamp(1.0, 5000.0))
        }
        "A5" => (210.0, 148.0),
        "A3" => (420.0, 297.0),
        "A2" => (594.0, 420.0),
        "A1" => (841.0, 594.0),
        "A0" => (1189.0, 841.0),
        "A" | "USLetter" => inch(11.0, 8.5),
        "B" | "USLedger" => inch(17.0, 11.0),
        "C" => inch(22.0, 17.0),
        "D" => inch(34.0, 22.0),
        "E" => inch(44.0, 34.0),
        "USLegal" => inch(14.0, 8.5),
        "GERBER" => inch(32.0, 32.0),
        _ => (297.0, 210.0),
    };
    let (w, h) = (mm(w), mm(h));
    if words.next() == Some("portrait") {
        (h, w)
    } else {
        (w, h)
    }
}

/// The frame and title block that KiCad uses unless told otherwise.
/// From common/drawing_sheet/drawing_sheet_default_description.cpp.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_has_the_size_its_name_says() {
        assert_eq!(paper("A4"), (mm(297.0), mm(210.0)));
        assert_eq!(paper("A3 portrait"), (mm(297.0), mm(420.0)));
        assert_eq!(paper("User 200.5 100"), (mm(200.5), mm(100.0)));
        assert_eq!(paper("User x 1e99"), (mm(297.0), mm(5000.0)));
        assert_eq!(paper("nonsense"), paper("A4"));
    }

    #[test]
    fn long_words_go_on_the_next_line() {
        let style = plain(mm(1.0), HAlign::Left, VAlign::Top);
        let room = text::width("one two", &style) as Nm + 2 * PEN;
        assert_eq!(
            wrap("one two three four\nfive", &style, room),
            "one two\nthree\nfour\nfive"
        );
        assert_eq!(wrap("indivisible", &style, 1), "indivisible");
    }
}
