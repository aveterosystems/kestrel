//! Collects what is drawn as lists for the graphics card, and where each item can be clicked.

use ecad_model::*;
use ecad_nets::Item;

use crate::{
    flat::prims::{self, Class, Ink, Prim},
    geometry::Solid,
    mesh::{self, local},
    schematic::{
        letters::{Lettering, Set},
        net_signs::NetSigns,
        print::Printed,
        steps::{Drawing, Step},
    },
};

/// A thousandth of an inch.
pub const MIL: Nm = 25_400;
/// The usual width of lines and letters.
pub const PEN: Nm = 6 * MIL;

// How thin each kind of line may get on screen. The renderer fills in how many pixels each stands for.
/// Wires and buses.
pub const WIRE: Class = Class::Track;
/// Lines of symbols, labels and drawings.
pub const LINE: Class = Class::Graphic;
/// The strokes of letters.
pub const LETTER: Class = Class::Pad;
/// The frame around the sheet.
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
    /// Nets that parts take their power from, and grounds.
    Supply,
    Earth,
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
    Picture,
    /// The colours of nets, behind their wires.
    Band,
    Line,
    Dot,
    Letters,
    Cross,
}

/// Collects what is drawn, and where each item can be clicked.
pub struct Painter {
    pub origin: Point,
    pub lettering: Lettering,
    drawing: Drawing,
    levels: Vec<Level>,
    /// What each step is part of.
    owners: Vec<Option<Item>>,
    /// What is being drawn, if it is something on the sheet.
    pub owner: Option<Item>,
    pub hits: Vec<(Item, Solid)>,
    /// What shows of the nets it is drawn with.
    pub signs: NetSigns,
    /// How far the light has to come to what is drawn next.
    pub far: u32,
    /// Draws everything but the inside of bodies in gold.
    pub lit: bool,
    /// Everything drawn as it is, for a PDF, when that is asked for.
    pub(super) printed: Option<Vec<(Level, Printed)>>,
}

impl Painter {
    /// Nothing yet, on a sheet whose places are counted from `origin`.
    pub fn new(origin: Point, lettering: Lettering) -> Self {
        Self {
            origin,
            lettering,
            drawing: Drawing::default(),
            levels: vec![],
            owners: vec![],
            owner: None,
            hits: vec![],
            signs: NetSigns::default(),
            far: 0,
            lit: false,
            printed: None,
        }
    }

    /// The colour of a wire or of what stands on one.
    pub fn wire_colour(&self, item: Item, usual: Shade) -> u32 {
        self.signs.colours.get(&item).copied().unwrap_or(usual as u32)
    }

    /// `size` is that of the text a line is part of, or zero for what never fades.
    pub fn add(&mut self, level: Level, class: Class, colour: u32, size: Nm, solids: &[Solid]) {
        let colour = self.shown(colour);
        if let Some(printed) = &mut self.printed {
            let solid = |solid: &Solid| {
                (
                    level,
                    Printed::Solid {
                        solid: solid.clone(),
                        colour,
                    },
                )
            };
            printed.extend(solids.iter().map(solid));
        }
        let (first, corners) = (self.drawing.inks.len() as u32, self.drawing.indices.len() as u32);
        for solid in solids {
            match solid {
                Solid::Poly(rings) => self.fill(rings, class, colour),
                _ => {
                    let prim = Prim::new(solid, class, 0, self.origin).map(|prim| Prim {
                        e: if size > 0 { size as f32 } else { prim.e },
                        ..prim
                    });
                    prim.into_iter().for_each(|prim| self.ink(prim, colour));
                }
            }
        }
        let bounds = solids.iter().fold(Rect::EMPTY, |r, s| r.union(s.bounds()));
        self.step(level, size, bounds, first, corners);
    }

    /// Letters with an outline, which `place` puts on the sheet. `size` is that of their text, and `bounds` holds it.
    pub fn letters(&mut self, colour: u32, size: Nm, set: &Set, place: impl Fn([f64; 2]) -> Point, bounds: Rect) {
        let colour = self.shown(colour);
        let (first, corners) = (self.drawing.inks.len() as u32, self.drawing.indices.len() as u32);
        for letter in &set.letters {
            let (from, to) = (place(letter.at), place([letter.at[0] + letter.em[0], letter.at[1]]));
            let prim = Prim {
                a: local(from, self.origin),
                b: local(to, from),
                r: letter.em[1] as f32,
                e: size as f32,
                bits: prims::LETTER | letter.number << 8,
                mask: 0,
            };
            self.ink(prim, colour);
            if let Some(ink) = self.drawing.inks.last_mut() {
                ink.line = set.lean as f32;
            }
        }
        self.step(Level::Letters, size, bounds, first, corners);
    }

    /// Ends what is drawn together, of which these were the first line and the first corner.
    fn step(&mut self, level: Level, size: Nm, bounds: Rect, first: u32, corners: u32) {
        if bounds.is_empty() {
            return;
        }
        self.levels.push(level);
        self.owners.push(self.owner);
        self.drawing.steps.push(Step {
            indices: corners..self.drawing.indices.len() as u32,
            inks: first..self.drawing.inks.len() as u32,
            min: local(bounds.min, self.origin),
            max: local(bounds.max, self.origin),
            size: size as f32,
            far: self.far,
        });
    }

    fn shown(&self, colour: u32) -> u32 {
        let gold = self.lit && colour != Shade::Body as u32;
        if gold { Shade::Gold as u32 } else { colour }
    }

    /// An area as triangles, with a soft line along its edge.
    fn fill(&mut self, rings: &[Vec<Point>], class: Class, colour: u32) {
        let ring = |r: &Vec<Point>| r.iter().map(|&p| local(p, self.origin)).collect();
        let rings: Vec<_> = rings.iter().map(ring).collect();
        for mesh in mesh::fill(&rings, &[], colour, &[0.0]) {
            let first = self.drawing.vertices.len() as u32;
            self.drawing.vertices.extend(mesh.vertices);
            self.drawing.indices.extend(mesh.indices.iter().map(|i| first + i));
            for edge in &mesh.edges {
                self.ink(Prim::edge(edge, class, 0), colour);
            }
        }
    }

    fn ink(&mut self, prim: Prim, colour: u32) {
        let mask = self.far | self.far << 16;
        self.drawing.inks.push(Ink {
            prim: Prim { mask, ..prim },
            colour,
            ..Default::default()
        });
    }

    /// A picture from a file. On screen the renderer draws these, so only a PDF is told.
    pub fn picture(&mut self, picture: &Picture) {
        if let Some(printed) = &mut self.printed {
            printed.push((Level::Picture, Printed::Picture(picture.clone())));
        }
    }

    /// Says where an item can be clicked.
    pub fn hit(&mut self, item: Item, solid: Solid) {
        self.hits.push((item, solid));
    }

    /// Everything in the order it is drawn, and where each item can be clicked.
    pub fn finish(self) -> (Drawing, Vec<(Item, Solid)>) {
        (self.drawing.ordered(&self.levels, &self.owners), self.hits)
    }

    /// A line through some points.
    pub fn strokes(&mut self, class: Class, colour: u32, width: Nm, points: &[Point]) {
        let r = width as f64 / 2.0;
        let solids: Vec<_> = points.windows(2).map(|p| Solid::Line { a: p[0], b: p[1], r }).collect();
        self.add(Level::Line, class, colour, 0, &solids);
    }
}
