//! Collects what is drawn as lists for the graphics card, and where each item can be clicked.

use std::ops::Range;

use ecad_model::*;
use ecad_nets::Item;

use crate::{
    flat::prims::{Class, Ink, Prim},
    geometry::Solid,
    mesh::{self, Local, Vertex, local},
};

pub const MIL: Nm = 25_400;
/// The usual width of lines and letters.
pub const PEN: Nm = 6 * MIL;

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
pub const FADED: u32 = 1 << 29;

/// A colour from the file, as the shader takes it apart. `fill` is for areas with writing on them.
pub fn own([r, g, b, a]: [u8; 4], fill: bool) -> u32 {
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

    /// A line through some points.
    pub fn strokes(&mut self, class: Class, colour: u32, width: Nm, points: &[Point]) {
        let r = width as f64 / 2.0;
        let solids: Vec<_> = points.windows(2).map(|p| Solid::Line { a: p[0], b: p[1], r }).collect();
        self.add(Level::Line, class, colour, 0, &solids);
    }
}
