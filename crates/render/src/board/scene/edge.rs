//! The board's outline as closed rings.

use std::collections::HashMap;

use ecad_model::*;

use crate::{
    board::layers::is_edge,
    geometry::{self, Solid},
};

/// Ends within 10 um count as touching, as in KiCad.
const NEAR: Nm = 10_000;

/// Joins the loose lines and arcs of the board's edge into closed rings. What does not close is left out.
pub(crate) fn edge_rings(board: &Board) -> Polygon {
    let left = paths(board);
    let cell = |p: Point| (p.x.div_euclid(NEAR), p.y.div_euclid(NEAR));
    let mut ends: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, path) in left.iter().enumerate() {
        ends.entry(cell(path[0])).or_default().push(i);
        ends.entry(cell(path[path.len() - 1])).or_default().push(i);
    }
    let near = |a: Point, b: Point| a.distance(b) <= NEAR as f64;
    let mut used = vec![false; left.len()];
    let mut rings = vec![];
    for i in 0..left.len() {
        if std::mem::replace(&mut used[i], true) {
            continue;
        }
        let mut ring = left[i].clone();
        loop {
            let end = ring[ring.len() - 1];
            if ring.len() > 2 && near(end, ring[0]) {
                rings.push(ring);
                break;
            }
            let (cx, cy) = cell(end);
            let around = (-1..=1).flat_map(|x| (-1..=1).map(move |y| (cx + x, cy + y)));
            let next = around
                .filter_map(|c| ends.get(&c))
                .flatten()
                .copied()
                .find(|&j| !used[j] && (near(left[j][0], end) || near(left[j][left[j].len() - 1], end)));
            let Some(j) = next else { break };
            used[j] = true;
            if near(left[j][0], end) {
                ring.extend(&left[j][1..]);
            } else {
                ring.extend(left[j].iter().rev().skip(1));
            }
        }
    }
    rings
}

/// Every line and arc drawn on the edge layer, as points.
fn paths(board: &Board) -> Vec<Vec<Point>> {
    let here = Placement::default();
    let own = board.shapes.iter().map(|s| (s, &here));
    let parts = board.footprints.iter();
    let all = own.chain(parts.flat_map(|f| f.shapes.iter().map(|s| (s, &f.place))));
    let mut solids = vec![];
    for (s, place) in all.filter(|(s, _)| is_edge(board, s.layer)) {
        let bare = Shape {
            width: 0,
            style: LineStyle::Solid,
            fill: Fill::None,
            ..s.clone()
        };
        geometry::shape(&bare, place, &mut solids);
    }
    let mut paths: Vec<_> = solids.iter().filter_map(points).collect();
    let mut needless = needless(paths.iter().map(|path| &**path), NEAR).into_iter();
    paths.retain(|_| needless.next() != Some(true));
    paths
}

fn points(solid: &Solid) -> Option<Vec<Point>> {
    match solid {
        Solid::Line { a, b, .. } => Some(vec![*a, *b]),
        Solid::Arc {
            c, radius, mid, half, ..
        } => {
            let n = ((half * 2.0) / (8.0 * geometry::TOLERANCE as f64 / radius.max(1.0)).sqrt())
                .ceil()
                .clamp(2.0, 1e4) as usize;
            let point = |i: usize| {
                let a = mid - half + 2.0 * half * i as f64 / n as f64;
                *c + Point::new((radius * a.cos()).round() as Nm, (radius * a.sin()).round() as Nm)
            };
            Some((0..=n).map(point).collect())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn an_outline_drawn_twice_is_one_ring() {
        let layer = Layer {
            name: "Edge.Cuts".into(),
            title: None,
            kind: LayerKind::Edge,
            side: Side::Inner,
        };
        let corners = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0), (0.0, 0.0)].map(|(x, y)| Point::mm(x, y));
        let line = |ends: &[Point]| Shape {
            kind: ShapeKind::Line {
                start: ends[0],
                end: ends[1],
            },
            width: 100_000,
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        };
        let once: Vec<Shape> = corners.windows(2).map(line).collect();
        let twice = [once.clone(), once].concat();
        let board = Board {
            layers: Arc::new(vec![layer]),
            shapes: Arc::new(twice),
            ..Board::default()
        };
        assert_eq!(edge_rings(&board).len(), 1);
    }
}
