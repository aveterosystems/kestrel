//! Turns each thing on the board into solids, outlines and marks.

use std::{slice, sync::Arc};

use ecad_model::*;
use rayon::prelude::*;

use super::{DETAIL, LEVELS};
use crate::{
    board::layers::{exists, is_edge},
    flat::{
        palette::BOARD,
        prims::{Class, Ink, Prim},
    },
    geometry::{self, Solid},
    mesh::{self, Local, local},
};

/// What one part of the board adds.
#[derive(Default)]
pub(super) struct Collected {
    pub origin: Point,
    /// Drawn alike at every level of detail.
    pub plain: Vec<Prim>,
    /// Drawn lines, for each level of detail.
    pub fine: [Vec<Prim>; LEVELS],
    pub polys: Vec<Poly>,
    pub marks: Vec<Ink>,
}

/// An outline to fill with triangles.
pub(super) struct Poly {
    pub rings: Vec<Vec<Local>>,
    /// Rings to cut out of it.
    pub cut: Vec<Vec<Local>>,
    pub class: Class,
    pub layer: usize,
    /// A zone's net, place and fill.
    pub fill: Option<(NetId, (u32, u32))>,
    pub mask: u32,
}

/// Everything on a board, one part after the other. `rings` are those of its edge.
pub(super) fn collect(board: &Board, origin: Point, rings: &Polygon) -> Vec<Collected> {
    let part = |f: &Arc<Footprint>| {
        let mut out = Collected::new(origin);
        out.part(f, board);
        out.thin();
        out
    };
    let mut all: Vec<Collected> = board.footprints.par_iter().map(part).collect();
    let mut own = Collected::new(origin);
    own.board(board, rings);
    own.thin();
    all.push(own);
    all
}

impl Collected {
    fn new(origin: Point) -> Self {
        Self {
            origin,
            ..Default::default()
        }
    }

    /// What lies on the board itself.
    fn board(&mut self, board: &Board, rings: &Polygon) {
        let here = Placement::default();
        for t in board.tracks.iter().filter(|t| exists(board, t.layer)) {
            self.solids(&geometry::track(t), Class::Track, t.layer.0 as usize, u32::MAX);
        }
        board.vias.iter().for_each(|v| self.via(v, board));
        for (i, z) in (0..).zip(board.zones.iter()) {
            self.zone(z, Some(i), &here, board);
        }
        self.shapes(&board.shapes, &here, board);
        self.edge(&board.shapes, &here, board);
        board.texts.iter().for_each(|t| self.text(t, None, board));
        if !rings.is_empty() {
            self.poly(rings, Class::Graphic, BOARD, u32::MAX);
        }
    }

    fn part(&mut self, f: &Footprint, board: &Board) {
        self.shapes(&f.shapes, &f.place, board);
        f.pads.iter().for_each(|p| self.pad(p, &f.place, board));
        let fields = f.properties.iter().filter_map(|p| p.text.as_ref());
        for t in fields.chain(&f.texts).filter(|t| t.visible) {
            let placed = Text {
                at: f.place.apply(t.at),
                ..t.clone()
            };
            self.text(&placed, Some(f), board);
        }
        f.zones.iter().for_each(|z| self.zone(z, None, &f.place, board));
        self.edge(&f.shapes, &f.place, board);
    }

    pub(super) fn solids(&mut self, solids: &[Solid], class: Class, layer: usize, mask: u32) {
        for s in solids {
            match s {
                Solid::Poly(rings) => self.poly(rings, class, layer, mask),
                s => self
                    .plain
                    .extend(Prim::new(s, class, layer, self.origin).map(|p| Prim { mask, ..p })),
            }
        }
    }

    pub(super) fn poly(&mut self, rings: &[Vec<Point>], class: Class, layer: usize, mask: u32) {
        self.polys.push(Poly {
            rings: self.local(rings),
            cut: vec![],
            class,
            layer,
            fill: None,
            mask,
        });
    }

    pub(super) fn local(&self, rings: &[Vec<Point>]) -> Vec<Vec<Local>> {
        let ring = |r: &Vec<Point>| r.iter().map(|&p| local(p, self.origin)).collect();
        rings.iter().map(ring).collect()
    }

    fn shapes(&mut self, shapes: &[Shape], place: &Placement, board: &Board) {
        for s in shapes
            .iter()
            .filter(|s| exists(board, s.layer) && !is_edge(board, s.layer))
        {
            let mut solids = vec![];
            geometry::shape(s, place, &mut solids);
            let layer = s.layer.0 as usize;
            // Lines wait to be thinned with their neighbours; the rest are as simple as they get.
            for s in &solids {
                match s {
                    Solid::Line { .. } => self.fine[0].extend(Prim::new(s, Class::Graphic, layer, self.origin)),
                    _ => self.solids(slice::from_ref(s), Class::Graphic, layer, u32::MAX),
                }
            }
        }
    }

    /// The board's edge is drawn as given, but never thinned or dashed.
    fn edge(&mut self, shapes: &[Shape], place: &Placement, board: &Board) {
        for s in shapes.iter().filter(|s| is_edge(board, s.layer)) {
            let mut solids = vec![];
            geometry::shape(s, place, &mut solids);
            self.solids(&solids, Class::Graphic, s.layer.0 as usize, u32::MAX);
        }
    }

    /// Joins drawn lines that meet end to end and drops corners too small to see.
    fn thin(&mut self) {
        let [all, rest @ ..] = &mut self.fine;
        let mut i = 0;
        while i < all.len() {
            let first = all[i];
            let (path, used) = path(&all[i..]);
            for (level, out) in rest.iter_mut().enumerate() {
                let kept = mesh::thin(&path, DETAIL[level + 1]);
                out.extend(kept.windows(2).map(|w| Prim {
                    a: w[0],
                    b: w[1],
                    ..first
                }));
            }
            i += used;
        }
    }
}

/// Follows lines from the first for as long as each starts where the last one ended, and says how many that were.
fn path(lines: &[Prim]) -> (Vec<Local>, usize) {
    let first = lines[0];
    let mut path = vec![first.a, first.b];
    let mut next = 1;
    while let Some(p) = lines.get(next).filter(|p| p.r == first.r && p.bits == first.bits) {
        let end = path[path.len() - 1];
        if p.a == end {
            path.push(p.b);
        } else if p.b == end {
            path.push(p.a);
        } else if next == 1 && (p.a == first.a || p.b == first.a) {
            path.reverse();
            continue;
        } else {
            break;
        }
        next += 1;
    }
    (path, next)
}
