//! The few worst places on the copper, each with its cause in words.

use std::collections::HashMap;

use ecad_model::{Board, LayerId, NetId, PadKind, Point, TrackShape, to_mm};

use super::{HoleResult, Place, Power};
use crate::copper;
use crate::map::Map;

/// Density is averaged over squares at least this wide. The density at the very corner of copper
/// has no limit, so its peak would only measure the mesh.
const PATCH: f64 = 1e5;
/// Places closer than this to a worse one are the same place to the user.
const APART: f64 = 2e6;
/// On each net.
const MOST: usize = 5;

/// A place that may be one of the worst.
struct Candidate {
    at: Point,
    density: f64,
    net: NetId,
    on: On,
}

enum On {
    Copper(LayerId),
    /// A place in [`Power::holes`].
    Hole(usize),
}

/// The densest places first, a few on each net.
pub(super) fn worst(board: &Board, power: &Power) -> Vec<Place> {
    let mut candidates: Vec<Candidate> = power.maps.iter().flat_map(densest_patches).collect();
    candidates.extend(power.holes.iter().enumerate().take(500).map(|(i, h)| Candidate {
        at: h.at,
        density: h.density,
        net: h.net,
        on: On::Hole(i),
    }));
    candidates.sort_by(|a, b| b.density.total_cmp(&a.density));
    let mut out: Vec<Place> = Vec::new();
    for c in candidates {
        let known = || out.iter().filter(|p| p.net == c.net);
        if c.density <= 0.0 || known().count() == MOST || known().any(|p| p.at.distance(c.at) < APART) {
            continue;
        }
        let (layer, cause) = match c.on {
            On::Copper(layer) => (Some(layer), cause_on_copper(board, c.net, layer, c.at)),
            On::Hole(i) => (None, cause_in_hole(&power.holes[i])),
        };
        out.push(Place {
            at: c.at,
            layer,
            net: c.net,
            density: c.density,
            cause,
        });
    }
    out
}

/// The densest patches of one map, each at the middle of its current.
fn densest_patches(map: &Map) -> impl Iterator<Item = Candidate> + use<> {
    let mut patches: HashMap<(i64, i64, i64), [f64; 4]> = HashMap::new();
    for s in map.squares() {
        let wide = s.side.max(PATCH);
        let key = [0, 1].map(|k| ((s.min[k] + s.side / 2.0) / wide).floor() as i64);
        let area = s.covered * s.side * s.side;
        let sum = patches.entry((key[0], key[1], wide as i64)).or_default();
        sum[0] += area;
        sum[1] += area * s.density;
        sum[2] += area * s.density * (s.min[0] + s.side / 2.0);
        sum[3] += area * s.density * (s.min[1] + s.side / 2.0);
    }
    // A sliver of copper at the edge of a patch is not a place of its own.
    let real = patches
        .into_iter()
        .filter(|((_, _, w), s)| s[0] > 0.1 * (*w as f64).powi(2) && s[1] > 0.0);
    let mut best: Vec<_> = real.map(|(_, s)| (s[1] / s[0], s[2] / s[1], s[3] / s[1])).collect();
    best.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)));
    let (layer, net) = (map.layer, map.net.unwrap_or_default());
    best.into_iter().take(500).map(move |(density, x, y)| Candidate {
        at: Point::new(x as i64, y as i64),
        density,
        net,
        on: On::Copper(layer),
    })
}

fn cause_in_hole(h: &HoleResult) -> String {
    let what = if h.via { "via" } else { "plated pin" };
    format!("A {what} with a {:.2} mm hole carries {:.3} A", h.drill_mm, h.amps)
}

fn cause_on_copper(board: &Board, net: NetId, layer: LayerId, at: Point) -> String {
    let name = board.layers.get(layer.0 as usize).map_or("", |l| &l.name);
    let near = |a: Point, b: Point| {
        let d = [(b.x - a.x) as f64, (b.y - a.y) as f64];
        let long = d[0] * d[0] + d[1] * d[1];
        let t = ((at.x - a.x) as f64 * d[0] + (at.y - a.y) as f64 * d[1]) / long.max(1.0);
        let t = t.clamp(0.0, 1.0);
        at.distance(Point::new(a.x + (t * d[0]) as i64, a.y + (t * d[1]) as i64))
    };
    for fp in board.footprints.iter() {
        for p in fp
            .pads
            .iter()
            .filter(|p| p.net == net && p.kind != PadKind::Unplated && p.layers.contains(layer))
        {
            let size = p.on(layer).size;
            if copper::pad_centre(fp, p).distance(at) < size.0.max(size.1) as f64 / 2.0 + 2e5 {
                return format!("Current crowds into pad {} of {} on {name}", p.number, fp.reference());
            }
        }
    }
    let tracks = board.tracks.iter().filter(|t| t.net == net && t.layer == layer);
    let under = tracks.filter(|t| {
        let d = match &t.shape {
            TrackShape::Line { start, end } => near(*start, *end),
            TrackShape::Arc(a) => a
                .flatten(10_000)
                .windows(2)
                .map(|w| near(w[0], w[1]))
                .fold(f64::MAX, f64::min),
        };
        d < t.width as f64 / 2.0 + 2e4
    });
    if let Some(t) = under.min_by_key(|t| t.width) {
        return format!("The track on {name} is only {:.2} mm wide", to_mm(t.width));
    }
    for v in board.vias.iter().filter(|v| v.net == net) {
        if v.at.distance(at) < v.size_on(layer) as f64 / 2.0 + 2e5 {
            return format!("Current crowds into a via on {name}");
        }
    }
    format!("The copper area on {name} narrows here")
}
