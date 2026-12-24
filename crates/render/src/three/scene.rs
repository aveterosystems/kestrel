//! What the 3D view needs beside the 2D scene: heights, the board's body, its holes and where parts stand.
//! Slow work, so it belongs on a background thread.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use bytemuck::{Pod, Zeroable};
use ecad_model::*;
use i_overlay::{
    core::{fill_rule::FillRule, overlay::Overlay, overlay_rule::OverlayRule},
    i_float::int::point::IntPoint,
};
use i_triangle::int::unchecked::IntUncheckedTriangulatable;

use crate::{
    board::{self, layers::copper_mask, scene::edge::edge_rings},
    geometry,
    mesh::{Local, local},
    three::{
        camera::Volume,
        parts::{Placed, place},
        stack::{PLATING, Stack},
    },
};

/// Seen from the origin of the scene, in millimetres. Good to 10 nm across a board half a metre wide.
pub fn mm(p: Local) -> [f32; 2] {
    p.map(|v| (v as f64 / MM as f64) as f32)
}

/// A drilled or milled hole, as an instance: a round-ended slot, or a circle when both ends are one place.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Hole {
    pub a: Local,
    pub b: Local,
    /// Half its width in nanometres, without plating.
    pub r: f32,
    /// How thick the copper on its wall is, in nanometres. None makes it bare.
    pub plating: f32,
    /// The copper layers it goes through.
    pub span: u32,
    /// Its net, and 1 << 31 for a via.
    pub net: u32,
}

pub const VIA: u32 = 1 << 31;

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

pub struct Scene {
    pub flat: Arc<board::Scene>,
    pub stack: Stack,
    /// The board's face, corners in millimetres and triangles.
    pub(crate) face: (Vec<[f32; 2]>, Vec<u32>),
    pub(crate) walls: Vec<Wall>,
    /// Holes of parts first, then vias.
    pub(crate) holes: Vec<Hole>,
    pub(crate) open: u32,
    pub(crate) placed: Vec<Placed>,
    /// Paths as written, and the first part that uses each.
    pub(crate) models: Vec<(Arc<str>, u32)>,
}

type Ring = Vec<IntPoint<i32>>;

fn ring(points: &[Point], origin: Point) -> Ring {
    let point = |p: &Point| {
        let [x, y] = local(*p, origin);
        IntPoint::new(x, y)
    };
    points.iter().map(point).collect()
}

impl Scene {
    /// Everything but the models themselves, which [`GpuScene::load`](super::GpuScene::load) brings later.
    pub fn build(flat: Arc<board::Scene>) -> Self {
        let board = &flat.board;
        let stack = Stack::new(board);
        let origin = flat.origin;
        let (holes, open) = holes(board, origin);
        let mut rings: Vec<Ring> = edge_rings(board).iter().map(|r| ring(r, origin)).collect();
        if rings.is_empty() {
            rings = vec![ring(&geometry::corners(&flat.outline), origin)];
        }
        let (face, walls) = body(rings, &holes[..open as usize]);

        let mut models: Vec<(Arc<str>, u32)> = vec![];
        let mut known: HashMap<Arc<str>, u32> = HashMap::new();
        let mut placed = vec![];
        let surface = stack.lands();
        for (i, f) in board.footprints.iter().enumerate() {
            for m in f.models.iter().filter(|m| m.visible && m.opacity > 0.0) {
                let model = *known.entry(m.path.clone()).or_insert_with(|| {
                    models.push((m.path.clone(), i as u32));
                    models.len() as u32 - 1
                });
                let to = place(f, m, origin, surface);
                if to.is_finite() {
                    placed.push(Placed {
                        part: i as u32,
                        model,
                        to,
                        opacity: m.opacity.clamp(0.0, 1.0) as f32,
                    });
                }
            }
        }
        Self {
            stack,
            face,
            walls,
            holes,
            open,
            placed,
            models,
            flat,
        }
    }

    /// The board without its parts, in nanometres.
    pub fn volume(&self) -> Volume {
        let r = self.flat.outline;
        let [top, bottom] = self.stack.faces().map(|z| z * MM as f64);
        Volume {
            min: [r.min.x as f64, r.min.y as f64, bottom],
            max: [r.max.x as f64, r.max.y as f64, top],
        }
    }

    /// The heights of the board's top and bottom face, in nanometres. The 2D camera shows one or the other.
    pub fn faces(&self) -> [f64; 2] {
        self.stack.faces().map(|z| z * MM as f64)
    }

    /// How high the top of a copper layer is with the layers `spread` apart, in nanometres.
    pub fn height_of(&self, layer: LayerId, spread: f64) -> Option<f64> {
        let i = self.stack.copper.iter().position(|l| *l == layer)?;
        let up = (self.stack.copper.len() - 1) as f64 / 2.0 - i as f64;
        Some(self.stack.copper_at(i)[0] * MM as f64 + up * spread)
    }
}

/// Holes of parts, then vias, and how many are the first kind.
fn holes(board: &Board, origin: Point) -> (Vec<Hole>, u32) {
    let copper: Vec<LayerId> = board.copper().take(32).collect();
    let all = copper_mask(board, copper.iter().copied().collect());
    let mut out = vec![];
    for f in board.footprints.iter() {
        for p in &f.pads {
            let Some((w, h)) = p.drill.filter(|d| d.0 > 0 && d.1 > 0) else {
                continue;
            };
            let at = f.place.apply(p.at);
            let half = (w - h).abs() / 2;
            let along = if w > h {
                Point::new(half, 0)
            } else {
                Point::new(0, half)
            };
            let along = along.rotated(p.angle);
            out.push(Hole {
                a: local(at - along, origin),
                b: local(at + along, origin),
                r: w.min(h) as f32 / 2.0,
                plating: if p.kind == PadKind::Unplated {
                    0.0
                } else {
                    (PLATING * MM as f64) as f32
                },
                span: all,
                net: p.net.0,
            });
        }
    }
    let open = out.len() as u32;
    for v in board.vias.iter().filter(|v| v.drill > 0) {
        let find = |l: LayerId| copper.iter().position(|c| *c == l);
        let (from, to) = (
            find(v.span.0).unwrap_or(0),
            find(v.span.1).unwrap_or(copper.len().saturating_sub(1)),
        );
        let (from, to) = (from.min(to), from.max(to));
        let at = local(v.at, origin);
        out.push(Hole {
            a: at,
            b: at,
            r: v.drill as f32 / 2.0,
            plating: (PLATING * MM as f64) as f32,
            span: (from..=to).fold(0, |m, i| m | 1u32.checked_shl(i as u32).unwrap_or(0)),
            net: v.net.0 | VIA,
        });
    }
    (out, open)
}

type Body = ((Vec<[f32; 2]>, Vec<u32>), Vec<Wall>);

/// The face as triangles and the side around it, less the holes that break through the edge.
fn body(rings: Vec<Ring>, holes: &[Hole]) -> Body {
    // Cells a millimetre wide that the edge goes through, so that few holes have to be looked at.
    const CELL: i32 = MM as i32;
    let mut near: HashSet<[i32; 2]> = HashSet::new();
    for r in &rings {
        for (a, b) in r.iter().zip(r.iter().cycle().skip(1)) {
            let long = (b.x as f64 - a.x as f64).hypot(b.y as f64 - a.y as f64);
            let n = (long / CELL as f64 * 2.0).ceil().max(1.0) as i64;
            for i in 0..=n {
                let at = |a: i32, b: i32| (a as i64 + (b as i64 - a as i64) * i / n) as i32;
                near.insert([at(a.x, b.x).div_euclid(CELL), at(a.y, b.y).div_euclid(CELL)]);
            }
        }
    }
    let round = |h: &Hole| {
        let (r, far) = (h.r as f64 + h.plating as f64, h.r as i32 + CELL);
        let cells = |k: usize| {
            let (lo, hi) = (h.a[k].min(h.b[k]) - far, h.a[k].max(h.b[k]) + far);
            lo.div_euclid(CELL)..=hi.div_euclid(CELL)
        };
        let at = |p: Local| Point::new(p[0] as Nm, p[1] as Nm);
        let solid = geometry::Solid::Line {
            a: at(h.a),
            b: at(h.b),
            r,
        };
        cells(0)
            .any(|x| cells(1).any(|y| near.contains(&[x, y])))
            .then_some(solid)
    };
    let mut cuts: Vec<(geometry::Solid, bool)> = vec![];
    for h in holes {
        cuts.extend(round(h).map(|s| (s, h.plating > 0.0)));
    }
    let clip: Vec<Ring> = cuts
        .iter()
        .flat_map(|(s, _)| s.outline(geometry::TOLERANCE))
        .map(|r| {
            let mut r = ring(&r, Point::ZERO);
            // All one way round, or two that overlap would cancel out.
            let turn: f64 = r
                .iter()
                .zip(r.iter().cycle().skip(1))
                .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
                .sum();
            if turn < 0.0 {
                r.reverse();
            }
            r
        })
        .collect();
    let whole = Overlay::from_subj(&rings).overlay(OverlayRule::Subject, FillRule::EvenOdd);
    // Only holes that break through the edge change it. Those inside are cut out by the shader.
    let shapes = if clip.is_empty() {
        whole
    } else {
        let subject: Vec<Ring> = whole.into_iter().flatten().collect();
        // Rings of the board already go opposite ways for outsides and holes, and none cross.
        Overlay::from_subj_and_clip(&subject, &clip).overlay(OverlayRule::Difference, FillRule::NonZero)
    };

    let (mut points, mut indices, mut walls) = (vec![], vec![], vec![]);
    for shape in &shapes {
        let mesh = shape.uncheck_triangulate();
        let first = points.len() as u32;
        points.extend(mesh.points().iter().map(|p| mm([p.x, p.y])));
        indices.extend(mesh.triangle_indices::<u32>().iter().map(|i| first + i));
        for r in shape {
            side(r, &cuts, &mut walls);
        }
    }
    ((points, indices), walls)
}

/// The walls along one ring. Corners that turn only a little are part of a curve and get a soft normal.
fn side(ring: &Ring, cuts: &[(geometry::Solid, bool)], out: &mut Vec<Wall>) {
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
            .any(|(s, plated)| *plated && s.distance(middle).abs() < 4.0 * geometry::TOLERANCE as f64);
        let corner = |k: usize, height: f32| Wall {
            at: mm(if k == 0 { [a.x, a.y] } else { [b.x, b.y] }),
            normal: ends[k],
            height,
            plated: plated as u8 as f32,
        };
        out.extend([(0, 0.0), (1, 0.0), (1, 1.0), (0, 0.0), (1, 1.0), (0, 1.0)].map(|(k, h)| corner(k, h)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(from: i32, to: i32) -> Ring {
        [[from, from], [to, from], [to, to], [from, to]]
            .map(|[x, y]| IntPoint::new(x, y))
            .to_vec()
    }

    fn area(face: &(Vec<[f32; 2]>, Vec<u32>)) -> f32 {
        let one = |t: &[u32; 3]| {
            let p = t.map(|i| face.0[i as usize]);
            let (u, v) = (
                [p[1][0] - p[0][0], p[1][1] - p[0][1]],
                [p[2][0] - p[0][0], p[2][1] - p[0][1]],
            );
            (u[0] * v[1] - u[1] * v[0]).abs() / 2.0
        };
        face.1.as_chunks::<3>().0.iter().map(one).sum()
    }

    #[test]
    fn the_body_has_its_cut_outs_and_half_holes() {
        const M: i32 = MM as i32;
        let hole = |x: i32, plating: f32| Hole {
            a: [x, 5 * M],
            b: [x, 5 * M],
            r: MM as f32,
            plating,
            ..Default::default()
        };
        let rings = vec![square(0, 10 * M), square(2 * M, 4 * M)];
        // One hole on the edge and one well inside, which is left to the shader.
        let (face, walls) = body(rings, &[hole(0, 1.0), hole(7 * M, 1.0)]);
        let want = 100.0 - 4.0 - std::f32::consts::PI / 2.0;
        assert!((area(&face) - want).abs() < 0.01, "{}", area(&face));
        let plated: f32 = walls
            .chunks(6)
            .filter(|w| w[0].plated > 0.0)
            .map(|w| (w[1].at[0] - w[0].at[0]).hypot(w[1].at[1] - w[0].at[1]))
            .sum();
        assert!((plated - std::f32::consts::PI).abs() < 0.01, "{plated}");
        // Walls look out of the board: away from its middle on the outside, into the cut-out within.
        for w in walls.chunks(6).filter(|w| w[0].plated == 0.0) {
            let at = [(w[0].at[0] + w[1].at[0]) / 2.0, (w[0].at[1] + w[1].at[1]) / 2.0];
            let next = [at[0] + w[0].normal[0] * 0.01, at[1] + w[0].normal[1] * 0.01];
            let in_board =
                |p: [f32; 2]| p.iter().all(|v| (0.0..=10.0).contains(v)) && !p.iter().all(|v| (2.0..=4.0).contains(v));
            assert!(!in_board(next), "{at:?} {:?}", w[0].normal);
        }
    }
}
