//! Turns each thing on the board into solids, outlines and marks.

use std::{slice, sync::Arc};

use ecad_model::*;
use rayon::prelude::*;

use super::{DETAIL, LEVELS, Owner};
use crate::{
    board::{
        Item,
        layers::{exists, is_edge},
    },
    flat::{
        net_colours::net_bits,
        palette::BOARD,
        prims::{Class, Ink, Prim, runs},
    },
    geometry::{self, Solid},
    mesh::{self, Local, local},
};

/// What one part of the board adds.
#[derive(Default)]
pub(super) struct Collected {
    pub origin: Point,
    /// What is being added now.
    pub owner: Owner,
    /// The net of the copper that is being added now.
    pub net: NetId,
    /// It is a part that is not placed.
    pub unplaced: bool,
    /// Drawn alike at every level of detail.
    pub plain: Vec<(Prim, Owner)>,
    /// Drawn lines, for each level of detail.
    pub fine: [Vec<(Prim, Owner)>; LEVELS],
    pub polys: Vec<Poly>,
    pub marks: Vec<(Ink, Owner)>,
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
    /// Copper layers it is on, all in a row, for things on several.
    pub mask: u32,
    pub owner: Owner,
    pub net: NetId,
}

/// Everything on a board, one part after the other. `rings` are those of its edge.
pub(super) fn collect(board: &Board, origin: Point, rings: &Polygon) -> Vec<Collected> {
    let part = |(i, f): (usize, &Arc<Footprint>)| {
        let mut out = Collected::new(origin);
        out.owner = Owner::of(Item::Footprint(i as u32));
        out.part(f, board);
        out.thin();
        out
    };
    let mut all: Vec<Collected> = board.footprints.par_iter().enumerate().map(part).collect();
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
        for (i, t) in (0..).zip(board.tracks.iter()).filter(|(_, t)| exists(board, t.layer)) {
            self.owner = Owner::of(Item::Track(i));
            self.net = t.net;
            self.solids(&geometry::track(t), Class::Track, t.layer.0 as usize, u32::MAX);
        }
        self.net = NetId::NONE;
        for (i, v) in (0..).zip(board.vias.iter()) {
            self.owner = Owner::of(Item::Via(i));
            self.via(v, board);
        }
        for (i, z) in (0..).zip(board.zones.iter()) {
            self.owner = Owner::of(Item::Zone(i));
            self.zone(z, Some(i), &here, board);
        }
        for (i, s) in (0..).zip(board.shapes.iter()) {
            self.owner = Owner::of(Item::Shape(i));
            self.shapes(slice::from_ref(s), &here, board);
            self.edge(slice::from_ref(s), &here, board);
        }
        for (i, t) in (0..).zip(board.texts.iter()) {
            self.owner = Owner::of(Item::Text(i));
            self.text(t, None, board);
        }
        self.owner = Owner::NONE;
        if !rings.is_empty() {
            self.poly(rings, Class::Graphic, BOARD, u32::MAX);
        }
    }

    fn part(&mut self, f: &Footprint, board: &Board) {
        self.unplaced = f.flags.do_not_fit;
        self.shapes(&f.shapes, &f.place, board);
        f.pads.iter().for_each(|p| self.pad(p, &f.place, board));
        let fields = f.properties.iter().filter_map(|p| p.text.as_ref());
        for t in fields.chain(&f.texts).filter(|t| t.visible) {
            self.text(&t.on_board(&f.place), Some(f), board);
        }
        f.zones.iter().for_each(|z| self.zone(z, None, &f.place, board));
        self.edge(&f.shapes, &f.place, board);
        if self.unplaced {
            self.cross(f, board);
        }
    }

    pub(super) fn solids(&mut self, solids: &[Solid], class: Class, layer: usize, mask: u32) {
        for s in solids {
            match s {
                Solid::Poly(rings) => self.poly(rings, class, layer, mask),
                s => self.prim(Prim::new(s, class, layer, self.origin).map(|p| Prim { mask, ..p })),
            }
        }
    }

    /// Adds one solid that is drawn alike at every level of detail.
    pub(super) fn prim(&mut self, prim: Option<Prim>) {
        self.plain.extend(prim.map(|p| (self.with_net(p), self.owner)));
    }

    fn with_net(&self, prim: Prim) -> Prim {
        Prim {
            bits: prim.bits | net_bits(self.net),
            ..prim
        }
    }

    /// Adds a mark over the layers.
    pub(super) fn mark(&mut self, ink: Ink) {
        self.marks.push((ink, self.owner));
    }

    pub(super) fn poly(&mut self, rings: &[Vec<Point>], class: Class, layer: usize, mask: u32) {
        // The corners of its triangles have room for layers that follow each other alone.
        for mask in runs(mask) {
            self.polys.push(Poly {
                rings: self.local(rings),
                cut: vec![],
                class,
                layer,
                fill: None,
                mask,
                owner: self.owner,
                net: self.net,
            });
        }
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
            self.net = s.net;
            let mut solids = vec![];
            geometry::shape(s, place, &mut solids);
            let (layer, class) = (s.layer.0 as usize, self.drawing(s.layer, board));
            // Lines wait to be thinned with their neighbours; the rest are as simple as they get.
            for s in &solids {
                match s {
                    Solid::Line { .. } => {
                        let prim = Prim::new(s, class, layer, self.origin);
                        self.fine[0].extend(prim.map(|p| (self.with_net(p), self.owner)));
                    }
                    _ => self.solids(slice::from_ref(s), class, layer, u32::MAX),
                }
            }
        }
        self.net = NetId::NONE;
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
            let (first, owner) = all[i];
            let (path, used) = path(&all[i..]);
            for (level, out) in rest.iter_mut().enumerate() {
                let kept = mesh::thin(&path, DETAIL[level + 1]);
                out.extend(kept.windows(2).map(|w| {
                    let (a, b) = (w[0], w[1]);
                    (Prim { a, b, ..first }, owner)
                }));
            }
            i += used;
        }
    }
}

/// What is drawn on a layer that is not copper. In the mask it leaves an opening.
pub(super) fn drawn(board: &Board, l: LayerId) -> Class {
    let layer = board.layers.get(l.0 as usize);
    if layer.is_some_and(|l| l.kind == LayerKind::Mask) {
        Class::Opening
    } else {
        Class::Graphic
    }
}

/// Follows lines from the first for as long as each starts where the last one ended, and says how many that were.
fn path(lines: &[(Prim, Owner)]) -> (Vec<Local>, usize) {
    let (first, owner) = lines[0];
    let mut path = vec![first.a, first.b];
    let mut next = 1;
    let alike = |(p, of): &&(Prim, Owner)| *of == owner && p.r == first.r && p.bits == first.bits;
    while let Some((p, _)) = lines.get(next).filter(alike) {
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
