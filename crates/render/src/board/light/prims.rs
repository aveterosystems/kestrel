//! Lit pieces as the graphics card takes them, each with how far light has to come to it.

use ecad_model::Point;

use super::{
    Light,
    pieces::{Piece, Pieces},
};
use crate::{
    board::{Item, Scene},
    flat::{
        net_colours::net_bits,
        palette::LIT,
        prims::{Class, Prim, bits},
    },
    geometry::Solid,
    mesh::{self, local},
};

/// How far it is to both ends of a prim, as the shader takes it apart.
fn ends(from: f64, to: f64) -> u32 {
    (from * 65535.0) as u32 | ((to * 65535.0) as u32) << 16
}

impl Light {
    /// `far` says how far light has to come to a place, as a share of the furthest.
    pub(super) fn add_pieces(&mut self, scene: &Scene, pieces: &Pieces, far: impl Fn(usize, Point) -> f64) {
        let layer = |p: &Piece| match p.item {
            Item::Track(i) => scene.board.tracks[i as usize].layer.0 as usize,
            // A pad on one layer has the colour of that layer.
            Item::Pad(..) if p.copper.count_ones() == 1 => {
                let own = scene.board.copper().nth(p.copper.trailing_zeros() as usize);
                own.map_or(LIT, |l| l.0 as usize)
            }
            _ => LIT,
        };
        // Alike next to alike makes few runs, and each run costs a draw.
        let mut order: Vec<&Piece> = pieces.all.iter().collect();
        order.sort_by_key(|p| (layer(p), p.copper));
        for p in order {
            let share = |i: usize| far(p.first + i, pieces.places[p.first + i]);
            let (class, last) = match p.item {
                Item::Track(_) => (Class::Track, 1),
                Item::Via(_) => (Class::Via, 0),
                _ => (Class::Pad, 0),
            };
            let first = [self.prims.len(), self.indices.len(), self.vertices.len()];
            self.add_solids(scene, &p.solids, class, layer(p), (share(0), share(last)));
            let net = net_bits(p.item.net(&scene.board));
            self.prims[first[0]..].iter_mut().for_each(|prim| prim.bits |= net);
            self.vertices[first[2]..]
                .iter_mut()
                .for_each(|corner| corner.net = net >> 16);
            let end = [self.prims.len(), self.indices.len()];
            for (runs, (first, end)) in [&mut self.runs, &mut self.odd]
                .into_iter()
                .zip(first.into_iter().zip(end))
            {
                let run = first as u32..end as u32;
                match runs.last_mut() {
                    _ if run.is_empty() => {}
                    Some(last) if (last.0, last.1, last.2.end) == (layer(p), p.copper, run.start) => {
                        last.2.end = run.end;
                    }
                    _ => runs.push((layer(p), p.copper, run)),
                }
            }
        }
    }

    /// `start` and `end` say how far light has to come to both ends of all the solids together.
    fn add_solids(&mut self, scene: &Scene, solids: &[Solid], class: Class, layer: usize, (start, end): (f64, f64)) {
        let at = |i: usize| start + (end - start) * i as f64 / solids.len() as f64;
        for (i, s) in solids.iter().enumerate() {
            let mask = match s {
                Solid::Arc { back: true, .. } => ends(at(i + 1), at(i)),
                _ => ends(at(i), at(i + 1)),
            };
            if let Solid::Poly(rings) = s {
                let ring = |r: &Vec<_>| r.iter().map(|&p| local(p, scene.origin)).collect();
                let rings: Vec<_> = rings.iter().map(ring).collect();
                let bits = bits(0, class, layer) | ((start * 65535.0) as u32) << 16;
                for m in mesh::fill(&rings, &[], bits, &[0.0]) {
                    let first = self.vertices.len() as u32;
                    self.vertices.extend(m.vertices);
                    self.indices.extend(m.indices.iter().map(|i| i + first));
                    self.prims.extend(m.edges.iter().map(|e| Prim {
                        mask: ends(start, start),
                        ..Prim::edge(e, class, layer)
                    }));
                }
            } else {
                self.prims
                    .extend(Prim::new(s, class, layer, scene.origin).map(|p| Prim { mask, ..p }));
            }
        }
    }
}
