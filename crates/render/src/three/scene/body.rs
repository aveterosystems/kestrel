//! The board's body: its face as triangles and the side around it, less the holes that break through the edge.

use std::collections::HashSet;

use bytemuck::{Pod, Zeroable};
use ecad_model::*;
use i_overlay::{
    core::{fill_rule::FillRule, overlay::Overlay, overlay_rule::OverlayRule},
    i_float::int::point::IntPoint,
};
use i_triangle::int::unchecked::IntUncheckedTriangulatable;

use super::{holes::Hole, mm};
use crate::{
    geometry::{Solid, TOLERANCE},
    mesh::{Local, local},
};

/// A corner of the board's side. The height is 1 at the top face and 0 at the bottom one.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Wall {
    pub at: [f32; 2],
    pub normal: [f32; 2],
    pub height: f32,
    /// 1 where a plated hole meets the edge.
    pub plated: f32,
}

pub(super) type Ring = Vec<IntPoint<i32>>;

pub(super) fn ring(points: &[Point], origin: Point) -> Ring {
    let point = |p: &Point| {
        let [x, y] = local(*p, origin);
        IntPoint::new(x, y)
    };
    points.iter().map(point).collect()
}

/// The board without its parts.
#[derive(Default)]
pub(super) struct Body {
    /// Corners in millimetres and triangles.
    pub face: (Vec<[f32; 2]>, Vec<u32>),
    pub walls: Vec<Wall>,
}

/// A hole that breaks through the edge, and whether it is plated.
type Cut = (Solid, bool);

impl Body {
    /// `rings` are the outline and the cut-outs of the board.
    pub fn new(rings: &[Ring], holes: &[Hole]) -> Self {
        let cuts = cuts(rings, holes);
        let mut out = Self::default();
        for shape in less(rings, &cuts) {
            let mesh = shape.uncheck_triangulate();
            let (points, indices) = &mut out.face;
            let first = points.len() as u32;
            points.extend(mesh.points().iter().map(|p| mm([p.x, p.y])));
            indices.extend(mesh.triangle_indices::<u32>().iter().map(|i| first + i));
            for ring in &shape {
                side(ring, &cuts, &mut out.walls);
            }
        }
        out
    }
}

/// Each corner of a ring with the next.
fn edges(ring: &[IntPoint<i32>]) -> impl Iterator<Item = (&IntPoint<i32>, &IntPoint<i32>)> {
    ring.iter().zip(ring.iter().cycle().skip(1))
}

/// Cells a millimetre wide, so that few holes have to be looked at.
const CELL: i32 = MM as i32;

/// The cells the edge goes through.
fn edge_cells(rings: &[Ring]) -> HashSet<[i32; 2]> {
    let mut out = HashSet::new();
    for (a, b) in rings.iter().flat_map(|r| edges(r)) {
        let long = (b.x as f64 - a.x as f64).hypot(b.y as f64 - a.y as f64);
        let n = (long / CELL as f64 * 2.0).ceil().max(1.0) as i64;
        for i in 0..=n {
            let at = |a: i32, b: i32| (a as i64 + (b as i64 - a as i64) * i / n) as i32;
            out.insert([at(a.x, b.x).div_euclid(CELL), at(a.y, b.y).div_euclid(CELL)]);
        }
    }
    out
}

/// The holes near the edge. Those inside are cut out by the shader.
fn cuts(rings: &[Ring], holes: &[Hole]) -> Vec<Cut> {
    let cells = edge_cells(rings);
    let near = |h: &&Hole| {
        let far = h.r as i32 + CELL;
        let across = |k: usize| {
            let (lo, hi) = (h.a[k].min(h.b[k]) - far, h.a[k].max(h.b[k]) + far);
            lo.div_euclid(CELL)..=hi.div_euclid(CELL)
        };
        across(0).any(|x| across(1).any(|y| cells.contains(&[x, y])))
    };
    let at = |p: Local| Point::new(p[0] as Nm, p[1] as Nm);
    let cut = |h: &Hole| {
        let (a, b, r) = (at(h.a), at(h.b), h.r as f64 + h.plating as f64);
        (Solid::Line { a, b, r }, h.plating > 0.0)
    };
    holes.iter().filter(near).map(cut).collect()
}

/// The board without what is cut away, as outsides that each have their holes with them.
fn less(rings: &[Ring], cuts: &[Cut]) -> Vec<Vec<Ring>> {
    let whole = Overlay::from_subj(rings).overlay(OverlayRule::Subject, FillRule::EvenOdd);
    if cuts.is_empty() {
        return whole;
    }
    let outline = |(solid, _): &Cut| solid.outline(TOLERANCE);
    let clip: Vec<Ring> = cuts.iter().flat_map(outline).map(|r| one_way(&r)).collect();
    // Rings of the board already go opposite ways for outsides and holes, and none cross.
    let subject: Vec<Ring> = whole.into_iter().flatten().collect();
    Overlay::from_subj_and_clip(&subject, &clip).overlay(OverlayRule::Difference, FillRule::NonZero)
}

/// All go the same way round, or two that overlap would cancel out.
fn one_way(points: &[Point]) -> Ring {
    let mut ring = ring(points, Point::ZERO);
    let turn = |(a, b): (&IntPoint<i32>, &IntPoint<i32>)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64;
    if edges(&ring).map(turn).sum::<f64>() < 0.0 {
        ring.reverse();
    }
    ring
}

/// The walls along one ring. Corners that turn only a little are part of a curve and get a soft normal.
fn side(ring: &Ring, cuts: &[Cut], out: &mut Vec<Wall>) {
    let n = ring.len();
    let way = |i: usize| {
        let (a, b) = (ring[i % n], ring[(i + 1) % n]);
        let (x, y) = (b.x as f64 - a.x as f64, b.y as f64 - a.y as f64);
        let long = x.hypot(y).max(1.0);
        // The filled side is on the left as y points up, so this points out of the board.
        [y / long, -x / long]
    };
    let soft = |i: usize, j: usize| {
        let (p, q) = (way(i), way(j));
        let sum = [p[0] + q[0], p[1] + q[1]];
        let long = sum[0].hypot(sum[1]);
        (p[0] * q[0] + p[1] * q[1] > 0.85).then(|| sum.map(|v| (v / long) as f32))
    };
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let own = way(i).map(|v| v as f32);
        let ends = [soft(i + n - 1, i).unwrap_or(own), soft(i, i + 1).unwrap_or(own)];
        let middle = Point::new(a.x.midpoint(b.x) as Nm, a.y.midpoint(b.y) as Nm);
        let plated = cuts
            .iter()
            .any(|(s, plated)| *plated && s.distance(middle).abs() < 4.0 * TOLERANCE as f64);
        let corner = |k: usize, height: f32| Wall {
            at: mm(if k == 0 { [a.x, a.y] } else { [b.x, b.y] }),
            normal: ends[k],
            height,
            plated: plated as u8 as f32,
        };
        out.extend([(0, 0.0), (1, 0.0), (1, 1.0), (0, 0.0), (1, 1.0), (0, 1.0)].map(|(k, h)| corner(k, h)));
    }
}
