//! Putting the equations of a board together, one way for heat to go after another.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::{Board, Rect};
use rayon::prelude::*;

use super::model::{BOTTOM, EDGE, Face, Heated, Model, TOP};
use super::parts::part_pads;
use super::planes::{Planes, SLICE};
use super::shape::Shape;
use super::shares::{areas, merge, spread_at};
use super::{COPPER, FINEST};
use crate::Failure;
use crate::control::Control;
use crate::equations::{Csr, Entry};
use crate::mesh::{Hint, Key, Sheet, Sizes, stiffness};
use crate::power::SIZES;
use crate::setup::Setup;
use crate::stack::Stack;

/// For the laminate, where nothing changes quickly.
const BOARD: Sizes = Sizes {
    largest: 2e6,
    smallest: 1e6,
};

impl Model {
    /// `split` holds the squares to split, by copper layer and last for the laminate. `half` scales
    /// every square and slab.
    pub(crate) fn new(
        board: &Board,
        setup: &Setup,
        shape: &Shape,
        split: &[HashSet<Key>],
        half: f64,
        control: &Control,
    ) -> Result<Self, Failure> {
        control.now("Fitting squares to the board")?;
        let sheets = sheets(board, setup, shape, split, half);
        control.check()?;
        let mut builder = Builder::new(setup, shape, sheets, half);
        let extras = builder.size;
        builder.conduct_along();
        builder.join_planes();
        builder.touch_layers(control)?;
        builder.open_bare_laminate();
        control.check()?;
        builder.add_holes();
        control.check()?;
        let parts = builder.add_parts(board)?;
        let girth = builder.open_edges();
        control.check()?;
        builder.finish(extras, parts, girth, control)
    }
}

/// A mesh for each copper layer, and last the one that all planes of laminate share.
fn sheets(board: &Board, setup: &Setup, shape: &Shape, split: &[HashSet<Key>], half: f64) -> Vec<Sheet> {
    let layers = shape.stack.copper.len();
    let hints = hints(board, setup, &shape.stack, half);
    let none = HashSet::new();
    (0..=layers)
        .into_par_iter()
        .map(|l| {
            let (rings, sizes) = if l < layers {
                (&shape.copper[l], SIZES)
            } else {
                (&shape.outline, BOARD)
            };
            Sheet::new(rings, sizes.times(half), &hints[l], split.get(l).unwrap_or(&none))
        })
        .collect()
}

/// Where heat enters, the mesh starts out fine.
fn hints(board: &Board, setup: &Setup, stack: &Stack, half: f64) -> Vec<Vec<Hint>> {
    let layers = stack.copper.len();
    let mut hints: Vec<Vec<Hint>> = vec![vec![]; layers + 1];
    for p in &setup.parts {
        for (layer, rings) in part_pads(board, stack, &p.part) {
            for r in rings.into_iter().map(Rect::around) {
                let short = (r.max.x - r.min.x).min(r.max.y - r.min.y) as f64;
                let mut hint = |to: usize, side: f64| {
                    hints[to].push(Hint {
                        min: [r.min.x as f64, r.min.y as f64],
                        max: [r.max.x as f64, r.max.y as f64],
                        side: side * half,
                    })
                };
                // The temperature bends within a heated pad, more so the larger it is.
                hint(layer, (short / 16.0).max(2.5e5).min(short / 4.0).max(FINEST[0]));
                hint(layers, short.clamp(3e5, 2e6));
            }
        }
    }
    hints
}

/// A heat conductance between two values.
pub(super) fn tied(a: u32, b: u32, g: f64) -> [Entry; 4] {
    [(a, a, g), (b, b, g), (a, b, -g), (b, a, -g)]
}

/// The equations so far.
pub(super) struct Builder<'a> {
    pub setup: &'a Setup,
    pub shape: &'a Shape,
    /// The copper of each layer, and where its values start.
    pub copper: Vec<(Sheet, usize)>,
    /// The mesh all laminate planes share, and where the values of the first one start.
    pub laminate: Sheet,
    pub first: usize,
    pub planes: Planes,
    /// How many values there are.
    pub size: usize,
    /// Conductance, in two lists that are joined at the end.
    pub entries: Vec<Entry>,
    pub loose: Vec<Entry>,
    pub faces: Vec<Face>,
    /// Square metres of laminate that belong to each value of a plane.
    pub everywhere: Vec<f64>,
}

impl<'a> Builder<'a> {
    fn new(setup: &'a Setup, shape: &'a Shape, mut sheets: Vec<Sheet>, half: f64) -> Self {
        let laminate = sheets.pop().unwrap_or_default();
        let mut size = 0;
        let mut copper = Vec::new();
        for s in sheets {
            let free = s.free;
            copper.push((s, size));
            size += free;
        }
        let planes = Planes::new(&shape.stack, SLICE * half);
        let first = size;
        size += planes.all.len() * laminate.free;
        Self {
            setup,
            shape,
            copper,
            everywhere: areas(&laminate, None),
            laminate,
            first,
            planes,
            size,
            entries: vec![],
            loose: vec![],
            faces: vec![],
        }
    }

    /// The value of a plane that stands where value `i` of the shared mesh does.
    pub(super) fn on_plane(&self, plane: usize, i: u32) -> u32 {
        (self.first + plane * self.laminate.free) as u32 + i
    }

    /// Along the copper, and along the laminate.
    fn conduct_along(&mut self) {
        let copper = &self.shape.stack.copper;
        self.entries = self
            .copper
            .par_iter()
            .enumerate()
            .flat_map_iter(|(l, (s, first))| along(s, *first, COPPER * copper[l].thickness))
            .collect();
        let once = along(&self.laminate, self.first, self.setup.laminate.along);
        for (p, plane) in self.planes.all.iter().enumerate() {
            let down = (p * self.laminate.free) as u32;
            let thick = 2.0 * plane.half;
            self.entries
                .extend(once.iter().map(|&(i, j, v)| (i + down, j + down, v * thick)));
        }
    }

    /// From plane to plane within a slab of several.
    fn join_planes(&mut self) {
        let k = self.setup.laminate.through;
        let below_copper: HashSet<usize> = self.planes.below.iter().flatten().copied().collect();
        for p in (1..self.planes.all.len()).filter(|p| !below_copper.contains(p)) {
            let g = k / (self.planes.all[p - 1].half + self.planes.all[p].half);
            for (m2, i) in self.everywhere.iter().zip(0..) {
                let ends = [p - 1, p].map(|p| self.on_plane(p, i));
                self.entries.extend(tied(ends[0], ends[1], g * m2));
            }
        }
    }

    /// Bare laminate outside the outermost copper, to the air.
    fn open_bare_laminate(&mut self) {
        let last = self.planes.all.len().max(1) - 1;
        let bare = self.shape.stack.bare;
        for (thickness, plane, way) in [(bare[0], 0, TOP), (bare[1], last, BOTTOM)] {
            if thickness > 0.0 {
                let inner = self.planes.all[plane].half / self.setup.laminate.through;
                for (&m2, i) in self.everywhere.iter().zip(0..) {
                    let value = self.on_plane(plane, i);
                    self.faces.push(Face { value, m2, inner, way });
                }
            }
        }
    }

    /// The edges to the air, in steps short enough to follow the mesh. Gives the metres round them.
    fn open_edges(&mut self) -> f64 {
        let mut girth = 0.0;
        let mut rim = Vec::new();
        for ring in &self.shape.outline {
            for (i, &a) in ring.iter().enumerate() {
                let b = ring[(i + 1) % ring.len()];
                let length = a.distance(b);
                girth += length * 1e-9;
                let n = (length / 2.5e5).ceil().max(1.0) as usize;
                for s in 0..n {
                    let t = (s as f64 + 0.5) / n as f64;
                    let at = |a: i64, b: i64| a as f64 + t * (b - a) as f64;
                    let near = spread_at(&self.laminate, [at(a.x, b.x), at(a.y, b.y)]);
                    rim.extend(near.into_iter().map(|(i, w)| (i, w * length / n as f64 * 1e-9)));
                }
            }
        }
        merge(&mut rim);
        // The laminate stands in for the thin edges of the copper as well.
        let laminates: f64 = self.planes.all.iter().map(|p| 2.0 * p.half).sum();
        let coppers: f64 = self.shape.stack.copper.iter().map(|c| c.thickness).sum();
        for (p, plane) in self.planes.all.iter().enumerate() {
            let tall = 2.0 * plane.half * (1.0 + coppers / laminates);
            for &(i, m) in &rim {
                self.faces.push(Face {
                    value: self.on_plane(p, i),
                    m2: m * tall,
                    inner: 0.0,
                    way: EDGE,
                });
            }
        }
        girth
    }

    fn finish(mut self, extras: usize, parts: Vec<Heated>, girth: f64, control: &Control) -> Result<Model, Failure> {
        self.entries.append(&mut self.loose);
        control.check()?;
        let base = Csr::from_entries(self.size, &self.entries);
        let face_m2: f64 = self.everywhere.iter().sum();
        let copper = self.copper.into_iter();
        Ok(Model {
            planes: self.planes,
            copper: copper.map(|(s, first)| (Arc::new(s), first)).collect(),
            board: (Arc::new(self.laminate), self.first),
            size: self.size,
            extras,
            base,
            faces: self.faces,
            parts,
            face_m2,
            length: face_m2.sqrt(),
            girth,
        })
    }
}

/// Conductance along a sheet that conducts `k` watts per kelvin for each square.
fn along(s: &Sheet, first: usize, k: f64) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::with_capacity(s.cells.len() * 18);
    for c in &s.cells {
        let m = stiffness(&c.moments).map(|row| row.map(|v| v * k));
        s.scatter(&c.nodes, &m, |i, j, v| {
            entries.push((i + first as u32, j + first as u32, v))
        });
    }
    entries
}
