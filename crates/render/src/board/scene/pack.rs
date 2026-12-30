//! Sorts everything on a board by layer and place into the lists the graphics card draws from.

use std::{mem, ops::Range};

use ecad_model::*;
use rayon::prelude::*;

use super::{
    Chunk, DETAIL, Fill, LEVELS, Owner, Owners, Part,
    chunks::{chunk, fading, middle, nearby},
    collect::{Collected, Poly},
};
use crate::{
    flat::{
        net_colours::net_bits,
        palette::{LAYERS, Palette},
        prims::{Class, Ink, Prim, bits, span},
    },
    mesh::{self, Mesh, Vertex},
};

/// Prims in a chunk, and triangles.
const PRIMS: usize = 512;
const TRIANGLES: usize = 1024;

/// The lists of a scene, which says what each holds.
#[derive(Default)]
pub(super) struct Lists {
    pub prims: Vec<Prim>,
    pub chunks: Vec<Chunk>,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub mesh_chunks: Vec<Chunk>,
    pub parts: Vec<Part>,
    pub fills: Vec<Fill>,
    pub marks: Vec<Ink>,
    pub mark_chunks: Vec<Chunk>,
    pub owners: Owners,
}

/// An outline with its triangles at each level of detail.
type Filled = (Poly, Vec<Mesh>);

pub(super) fn pack(all: Vec<Collected>) -> Lists {
    let mut plain = vec![];
    let mut fine = [const { vec![] }; LEVELS];
    let (mut marks, mut polys) = (vec![], vec![]);
    for one in all {
        plain.extend(one.plain);
        fine.iter_mut().zip(one.fine).for_each(|(to, from)| to.extend(from));
        marks.extend(one.marks);
        polys.extend(one.polys);
    }
    let mut meshes: Vec<Filled> = polys.into_par_iter().with_max_len(1).map(fill).collect();
    // Sorting by layer and then place is what lets a frame skip most of the board.
    let by_place = |(p, _): &(Prim, Owner)| (p.layer(), fading(p) == 0.0, nearby(middle(p.reach())));
    plain.par_sort_by_cached_key(by_place);
    fine.par_iter_mut().for_each(|f| f.par_sort_by_cached_key(by_place));
    marks.par_sort_by_cached_key(|(m, _): &(Ink, Owner)| (is_hole(m), nearby(m.prim.a)));
    meshes.par_sort_by_cached_key(|(p, _)| {
        let first = p.rings.first().and_then(|r| r.first());
        (p.layer, p.class != Class::Area, first.map_or(0, |&c| nearby(c)))
    });
    Lists::new(plain, &fine, meshes, marks)
}

/// Holes are drawn after everything that is copper.
pub(super) fn is_hole(mark: &Ink) -> bool {
    [Palette::Hole, Palette::ViaHole]
        .iter()
        .any(|&hole| mark.colour == hole as u32)
}

fn fill(p: Poly) -> Filled {
    let bits = bits(0, p.class, p.layer) | span(p.mask) << 16;
    let mut mesh = mesh::fill(&p.rings, &p.cut, bits, &DETAIL);
    let net = net_bits(p.net) >> 16;
    mesh.iter_mut()
        .flat_map(|m| &mut m.vertices)
        .for_each(|corner| corner.net = net);
    (p, mesh)
}

impl Lists {
    fn new(
        plain: Vec<(Prim, Owner)>,
        fine: &[Vec<(Prim, Owner)>; LEVELS],
        mut meshes: Vec<Filled>,
        marks: Vec<(Ink, Owner)>,
    ) -> Self {
        let fills = meshes.iter().filter_map(|(p, _)| {
            p.fill.map(|(net, zone)| Fill {
                net,
                layer: LayerId(p.layer as u8),
                zone,
                mesh: Default::default(),
                edges: Default::default(),
            })
        });
        let mut out = Self {
            fills: fills.collect(),
            parts: vec![Part::default(); LAYERS],
            ..Default::default()
        };
        (out.prims, out.owners.prims) = plain.into_iter().unzip();
        (out.marks, out.owners.marks) = marks.into_iter().unzip();
        let mut first = 0;
        for run in out.prims.chunk_by(|a, b| a.layer() == b.layer()) {
            let reach = run.iter().map(|p| (p.reach(), fading(p)));
            out.parts[run[0].layer()].plain = chunk(reach, first, PRIMS, 1, &mut out.chunks);
            first += run.len() as u32;
        }
        for (level, lines) in fine.iter().enumerate() {
            out.level(level, lines, &mut meshes);
        }
        let reach = out.marks.iter().map(|m| (m.prim.reach(), 0.0));
        chunk(reach, 0, PRIMS, 1, &mut out.mark_chunks);
        out
    }

    /// Adds one level of detail, layer by layer, with filled areas before the rest.
    fn level(&mut self, level: usize, mut lines: &[(Prim, Owner)], meshes: &mut [Filled]) {
        let mut fill = 0;
        for layer in 0..LAYERS {
            for areas in [true, false] {
                let (first_prim, first_index) = (self.prims.len(), self.indices.len());
                let mine = |p: &Poly| p.layer == layer && (p.class == Class::Area) == areas;
                for (poly, mesh) in meshes.iter_mut().filter(|m| mine(&m.0)) {
                    let (triangles, edges) = self.mesh(poly, mem::take(&mut mesh[level]));
                    if poly.fill.is_some() {
                        self.fills[fill].mesh[level] = triangles;
                        self.fills[fill].edges[level] = edges;
                        fill += 1;
                    }
                }
                if !areas {
                    let (mine, rest) = lines.split_at(lines.partition_point(|(p, _)| p.layer() == layer));
                    self.prims.extend(mine.iter().map(|m| m.0));
                    self.owners.prims.extend(mine.iter().map(|m| m.1));
                    lines = rest;
                }
                let (edges, mesh) = self.chunks_from(first_prim, first_index);
                let part = &mut self.parts[layer];
                if areas {
                    part.areas[level] = (edges, mesh);
                } else {
                    (part.fine[level], part.mesh[level]) = (edges, mesh);
                }
            }
        }
    }

    /// Adds triangles and their soft edges, and says where they went.
    fn mesh(&mut self, poly: &Poly, mesh: Mesh) -> (Range<u32>, Range<u32>) {
        let first_prim = self.prims.len() as u32;
        let first_index = self.indices.len() as u32;
        let first_vertex = self.vertices.len() as u32;
        self.prims.extend(mesh.edges.iter().map(|e| {
            let edge = Prim::edge(e, poly.class, poly.layer);
            Prim {
                bits: edge.bits | net_bits(poly.net),
                mask: poly.mask,
                ..edge
            }
        }));
        self.owners.prims.resize(self.prims.len(), poly.owner);
        self.indices.extend(mesh.indices.iter().map(|i| i + first_vertex));
        self.vertices.extend(mesh.vertices);
        let triangles = first_index..self.indices.len() as u32;
        self.owners.triangles.push((triangles.clone(), poly.owner));
        (triangles, first_prim..self.prims.len() as u32)
    }

    /// Chunks of all prims and triangles from two places on.
    fn chunks_from(&mut self, first_prim: usize, first_index: usize) -> (Range<usize>, Range<usize>) {
        let prims = self.prims[first_prim..].iter().map(|p| (p.reach(), fading(p)));
        let edges = chunk(prims, first_prim as u32, PRIMS, 1, &mut self.chunks);
        let vertices = &self.vertices;
        let reach = |t: &[u32; 3]| {
            let p = [0, 1, 2].map(|i| vertices[t[i] as usize].at);
            let pick = |f: fn(i32, i32) -> i32| [0, 1].map(|k| f(f(p[0][k], p[1][k]), p[2][k]));
            ([pick(i32::min), pick(i32::max)], 0.0)
        };
        let triangles = self.indices[first_index..].as_chunks::<3>().0.iter().map(reach);
        let mesh = chunk(triangles, first_index as u32, TRIANGLES, 3, &mut self.mesh_chunks);
        (edges, mesh)
    }
}
