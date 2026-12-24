//! The heat that fans out from the edges of copper.

use ecad_model::Point;
use rayon::prelude::*;

use super::contact::{Lump, Touching, gather, no_lumps};
use crate::copper::Outlines;
use crate::mesh::{Sheet, corner_weights};

/// Heat fans out from the edges of copper into the laminate, which squares and planes this coarse
/// cannot show. This much of the distance to the plane, added to the copper at each edge, makes a
/// strip agree within 4 % with the exact answer from half as wide as that distance upwards.
const FRINGE: f64 = 0.55;

/// Adds the fringe of some copper to where it touches a plane that lies `apart` metres away.
pub(super) fn add_fringe(copper: &Sheet, plane: &Sheet, rings: &Outlines, apart: f64, touching: &mut Touching) {
    let reach = FRINGE * apart * 1e9;
    let fringe: Vec<Lump> = rings
        .par_iter()
        .flat_map_iter(|ring| along_ring(copper, ring, reach))
        .collect();
    let mut edges = no_lumps(copper);
    for (i, m2, at) in fringe {
        let (cell, under) = (&copper.cells[i as usize], plane.near(at));
        let sq = copper.square(cell);
        if under.is_some_and(|c| plane.square(&plane.cells[c]).side < sq.side) {
            touching.pieces.push((i, m2, at));
            continue;
        }
        let weights = corner_weights(sq.local(at).map(|v| v.clamp(0.0, 1.0)));
        for (&n, w) in cell.nodes.iter().zip(weights) {
            gather(&mut edges[n as usize], m2 * w, at);
        }
    }
    touching.corners.extend(edges);
}

/// The square metres to add to the square at each step along an edge. Copper close by gets its share
/// of the gap.
fn along_ring(sheet: &Sheet, ring: &[Point], reach: f64) -> Vec<Lump> {
    let mut out = Vec::new();
    for (i, &a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let (along, length) = ([(b.x - a.x) as f64, (b.y - a.y) as f64], a.distance(b));
        let n = (length / reach.max(1e5)).ceil() as usize;
        for s in 0..n {
            let t = (s as f64 + 0.5) / n as f64;
            let away = |d: f64| {
                [
                    a.x as f64 + t * along[0] + d * along[1] / length,
                    a.y as f64 + t * along[1] - d * along[0] / length,
                ]
            };
            let inside = |side: f64| sheet.find(away(side * 2e3));
            let Some((cell, out_there)) = inside(-1.0).map(|c| (c, 1.0)).or(inside(1.0).map(|c| (c, -1.0))) else {
                continue;
            };
            let mut steps = (1..=12).map(|k| reach * k as f64 / 3.0);
            let gap = steps.find(|&d| sheet.find(away(out_there * d)).is_some());
            let wide = gap.map_or(reach, |g| reach * (g / (2.0 * reach)).tanh());
            out.push((cell as u32, length / n as f64 * wide * 1e-18, away(0.0)));
        }
    }
    out
}
