//! The few worst places on the copper, each with its cause in words.

use std::collections::HashMap;

use ecad_model::{Board, LayerId, NetId, PadKind, Point, TrackShape, to_mm};

use crate::copper;
use crate::power::{Place, Power};

/// Density is averaged over squares at least this wide. The density at the very corner of copper
/// has no limit, so its peak would only measure the mesh.
const PATCH: f64 = 1e5;
/// Places closer than this to a worse one are the same place to the user.
const APART: f64 = 2e6;
/// On each net.
const MOST: usize = 5;

pub(crate) fn worst(board: &Board, power: &Power) -> Vec<Place> {
    struct Spot {
        at: Point,
        density: f64,
        layer: Option<LayerId>,
        net: NetId,
        hole: usize,
    }
    let mut spots = Vec::new();
    for map in &power.maps {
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
        spots.extend(best.into_iter().take(500).map(|(density, x, y)| Spot {
            at: Point::new(x as i64, y as i64),
            density,
            layer: Some(map.layer),
            net: map.net.unwrap_or_default(),
            hole: 0,
        }));
    }
    spots.extend(power.holes.iter().enumerate().take(500).map(|(i, h)| Spot {
        at: h.at,
        density: h.density,
        layer: None,
        net: h.net,
        hole: i,
    }));
    spots.sort_by(|a, b| b.density.total_cmp(&a.density));
    let mut out: Vec<Place> = Vec::new();
    for s in spots {
        let known = || out.iter().filter(|p| p.net == s.net);
        if s.density <= 0.0 || known().count() == MOST || known().any(|p| p.at.distance(s.at) < APART) {
            continue;
        }
        let cause = match s.layer {
            None => {
                let h = &power.holes[s.hole];
                let what = if h.via { "via" } else { "plated pin" };
                format!("A {what} with a {:.2} mm hole carries {:.3} A", h.drill_mm, h.amps)
            }
            Some(layer) => on_copper(board, s.net, layer, s.at),
        };
        out.push(Place {
            at: s.at,
            layer: s.layer,
            net: s.net,
            density: s.density,
            cause,
        });
    }
    out
}

fn on_copper(board: &Board, net: NetId, layer: LayerId, at: Point) -> String {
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
            if copper::pad_centre(fp, p).distance(at) < p.size.0.max(p.size.1) as f64 / 2.0 + 2e5 {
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
        if v.at.distance(at) < v.size as f64 / 2.0 + 2e5 {
            return format!("Current crowds into a via on {name}");
        }
    }
    format!("The copper area on {name} narrows here")
}
