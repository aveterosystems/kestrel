//! Filled outlines as triangles, with the edges kept apart so the shader can soften them.

use bytemuck::{Pod, Zeroable};
use ecad_model::Point;
use i_overlay::{
    core::{fill_rule::FillRule, overlay::Overlay, overlay_rule::OverlayRule},
    i_float::int::point::IntPoint,
};
use i_triangle::int::unchecked::IntUncheckedTriangulatable;

/// A place on the board relative to the middle of the scene. Whole nanometres, so nothing shakes.
pub type Local = [i32; 2];

/// Nothing further than this from the middle of the scene can be drawn: a board 2 m across.
pub const REACH: i64 = 1_000_000_000;

/// A place counted from an origin, held within reach.
pub fn local(p: Point, origin: Point) -> Local {
    let d = p - origin;
    [d.x.clamp(-REACH, REACH) as i32, d.y.clamp(-REACH, REACH) as i32]
}

/// A corner of a filled area.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub at: Local,
    /// Which way to pull the corner in, a quarter of its real length.
    pub pull: [i16; 2],
    pub bits: u32,
    /// The net of copper, as the shader looks up its colour. 0 for none.
    pub net: u32,
}

/// One side of a filled outline, with the filled side on its left as x and y are drawn in school.
#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub a: Local,
    pub b: Local,
    /// Whether the outline turns outwards at either end.
    pub sharp: [bool; 2],
}

/// A filled area as triangles.
#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub edges: Vec<Edge>,
}

type Ring = Vec<IntPoint<i32>>;

/// Rings without crossings or cuts, grouped as one outside and its holes.
fn clean(rings: &[Vec<Local>], cut: &[Vec<Local>]) -> Vec<Vec<Ring>> {
    let ints = |rings: &[Vec<Local>]| -> Vec<Ring> {
        let points = |r: &Vec<Local>| r.iter().map(|p| IntPoint::new(p[0], p[1])).collect();
        rings.iter().filter(|r| r.len() > 2).map(points).collect()
    };
    let subject = ints(rings);
    if subject.is_empty() {
        return vec![];
    }
    let (rule, clip) = if cut.is_empty() {
        (OverlayRule::Subject, vec![])
    } else {
        (OverlayRule::Difference, ints(cut))
    };
    // A lone ring may cross itself and still mean all of its inside; with more than one the rest are holes.
    let fill = if subject.len() == 1 {
        FillRule::NonZero
    } else {
        FillRule::EvenOdd
    };
    Overlay::from_subj_and_clip(&subject, &clip).overlay(rule, fill)
}

/// The outline of several shapes as one. They may overlap, and any holes in them are left out.
pub fn join(rings: impl Iterator<Item = Vec<Local>>) -> Vec<Vec<Local>> {
    let turn = |r: &Ring| -> f64 {
        let next = r.iter().cycle().skip(1);
        r.iter()
            .zip(next)
            .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
            .sum()
    };
    let mut all: Vec<Ring> = rings
        .map(|r| r.iter().map(|p| IntPoint::new(p[0], p[1])).collect())
        .collect();
    all.iter_mut().filter(|r| turn(r) < 0.0).for_each(|r| r.reverse());
    let shapes =
        Overlay::from_subj_and_clip(&all, &Vec::<Ring>::new()).overlay(OverlayRule::Subject, FillRule::NonZero);
    let outer = shapes.into_iter().filter_map(|s| s.into_iter().next());
    outer.map(|r| r.iter().map(|p| [p.x, p.y]).collect()).collect()
}

/// Drops corners that stray less than `tolerance` from a straight line. Ported idea: Douglas and Peucker, 1973.
pub fn thin(points: &[Local], tolerance: f64) -> Vec<Local> {
    let n = points.len();
    if n < 3 || tolerance <= 0.0 {
        return points.to_vec();
    }
    let mut keep = vec![false; n];
    (keep[0], keep[n - 1]) = (true, true);
    let mut todo = vec![(0, n - 1)];
    while let Some((i, j)) = todo.pop() {
        let (a, b) = (points[i], points[j]);
        let d = [(b[0] - a[0]) as f64, (b[1] - a[1]) as f64];
        let len = d[0] * d[0] + d[1] * d[1];
        let stray = |p: Local| {
            let q = [(p[0] - a[0]) as f64, (p[1] - a[1]) as f64];
            let t = if len == 0.0 {
                0.0
            } else {
                ((q[0] * d[0] + q[1] * d[1]) / len).clamp(0.0, 1.0)
            };
            (q[0] - t * d[0]).hypot(q[1] - t * d[1])
        };
        let far = (i + 1..j)
            .map(|k| (k, stray(points[k])))
            .max_by(|p, q| p.1.total_cmp(&q.1));
        if let Some((k, s)) = far
            && s > tolerance
        {
            keep[k] = true;
            todo.extend([(i, k), (k, j)]);
        }
    }
    points.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

fn thin_ring(ring: &Ring, tolerance: f64) -> Ring {
    let mut points: Vec<Local> = ring.iter().map(|p| [p.x, p.y]).collect();
    // Split at the point furthest from the first, so a closed ring has two real ends to work from.
    let first = points[0];
    let reach = |p: &Local| (p[0] as f64 - first[0] as f64).hypot(p[1] as f64 - first[1] as f64);
    let far = (0..points.len())
        .max_by(|&i, &j| reach(&points[i]).total_cmp(&reach(&points[j])))
        .unwrap_or(0);
    points.push(first);
    let mut out = thin(&points[..=far], tolerance);
    out.pop();
    out.extend(thin(&points[far..], tolerance));
    out.pop();
    out.into_iter().map(|p| IntPoint::new(p[0], p[1])).collect()
}

/// One mesh for each tolerance. A tolerance of zero keeps every corner.
pub fn fill(rings: &[Vec<Local>], cut: &[Vec<Local>], bits: u32, tolerances: &[f64]) -> Vec<Mesh> {
    let whole = clean(rings, cut);
    let build = |&tolerance: &f64| {
        if tolerance == 0.0 {
            return triangles(&whole, bits);
        }
        let mut thinned: Vec<Vec<Local>> = vec![];
        let mut out = Mesh::default();
        for shape in &whole {
            thinned.clear();
            let rings = shape.iter().map(|r| thin_ring(r, tolerance)).filter(|r| r.len() > 2);
            thinned.extend(rings.map(|r| r.iter().map(|p| [p.x, p.y]).collect()));
            // Dropping corners can make sides cross, so it is cleaned again.
            out.join(triangles(&clean(&thinned, &[]), bits));
        }
        out
    };
    tolerances.iter().map(build).collect()
}

fn triangles(shapes: &[Vec<Ring>], bits: u32) -> Mesh {
    let mut out = Mesh::default();
    for shape in shapes {
        let first = out.vertices.len() as u32;
        let mesh = shape.uncheck_triangulate();
        for ring in shape {
            ring_edges(ring, bits, &mut out);
        }
        // The triangles name corners in an order of their own, so they are matched by place.
        let corners = &mut out.vertices[first as usize..];
        let mut order: Vec<u32> = (0..corners.len() as u32).collect();
        order.sort_unstable_by_key(|&i| corners[i as usize].at);
        for pair in order.windows(2).map(|w| [w[0] as usize, w[1] as usize]) {
            // Where two corners touch neither can be pulled in without opening a gap.
            if corners[pair[0]].at == corners[pair[1]].at {
                pair.iter().for_each(|&i| corners[i].pull = [0, 0]);
            }
        }
        let find = |p: &IntPoint<i32>| {
            let at = order.partition_point(|&i| corners[i as usize].at < [p.x, p.y]);
            order.get(at).copied().unwrap_or(0)
        };
        let names: Vec<u32> = mesh.points().iter().map(|p| first + find(p)).collect();
        out.indices
            .extend(mesh.triangle_indices::<u32>().iter().map(|&i| names[i as usize]));
    }
    out
}

fn ring_edges(ring: &Ring, bits: u32, out: &mut Mesh) {
    let n = ring.len();
    let dir = |i: usize| {
        let (a, b) = (ring[i % n], ring[(i + 1) % n]);
        let (x, y) = (b.x as f64 - a.x as f64, b.y as f64 - a.y as f64);
        let len = x.hypot(y).max(1.0);
        [x / len, y / len]
    };
    let turns: Vec<(bool, [i16; 2])> = (0..n)
        .map(|i| {
            let (p, q) = (dir(i + n - 1), dir(i));
            // Both normals point left, into the filled side.
            let sum = [-p[1] - q[1], p[0] + q[0]];
            let k = 1.0 + p[0] * q[0] + p[1] * q[1];
            let long = (sum[0] / k).hypot(sum[1] / k);
            let k = if long > 4.0 || !long.is_finite() {
                sum[0].hypot(sum[1]).max(1e-9) / 4.0
            } else {
                k
            };
            (
                p[0] * q[1] - p[1] * q[0] > 0.0,
                sum.map(|v| (v / k / 4.0 * 32767.0) as i16),
            )
        })
        .collect();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        out.vertices.push(Vertex {
            at: [a.x, a.y],
            pull: turns[i].1,
            bits,
            net: 0,
        });
        out.edges.push(Edge {
            a: [a.x, a.y],
            b: [b.x, b.y],
            sharp: [turns[i].0, turns[(i + 1) % n].0],
        });
    }
}

impl Mesh {
    fn join(&mut self, o: Mesh) {
        let first = self.vertices.len() as u32;
        self.vertices.extend(o.vertices);
        self.indices.extend(o.indices.iter().map(|i| i + first));
        self.edges.extend(o.edges);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(m: &Mesh) -> f64 {
        let p = |i: u32| m.vertices[i as usize].at.map(|v| v as f64);
        let one = |t: &[u32]| {
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        };
        // Signed on purpose: the shader relies on every triangle turning the same way.
        m.indices
            .chunks(3)
            .map(one)
            .inspect(|a| assert!(*a >= 0.0))
            .sum::<f64>()
            / 2.0
    }

    #[test]
    fn cuts_to_holes_disappear() {
        // A square with a square hole, joined by a cut there and back.
        let ring = vec![
            [0, 0],
            [100, 0],
            [100, 100],
            [0, 100],
            [0, 40],
            [40, 40],
            [40, 60],
            [60, 60],
            [60, 40],
            [40, 40],
            [0, 40],
        ];
        let [m] = fill(&[ring], &[], 0, &[0.0]).try_into().ok().unwrap();
        assert_eq!(area(&m), 10_000.0 - 400.0);
        assert_eq!(m.edges.len(), 8);
        assert!(
            !m.edges
                .iter()
                .any(|e| e.a[1] == 40 && e.b[1] == 40 && e.a[0].min(e.b[0]) < 40)
        );
        // The outside turns outwards at its corners and the hole turns inwards.
        assert_eq!(m.edges.iter().filter(|e| e.sharp == [true, true]).count(), 4);
        assert_eq!(m.edges.iter().filter(|e| e.sharp == [false, false]).count(), 4);
        // Corners pull into the copper.
        for v in &m.vertices {
            let outside = v.at.iter().any(|&c| c == 0 || c == 100);
            let to_middle = (50 - v.at[0]) * v.pull[0] as i32 + (50 - v.at[1]) * v.pull[1] as i32 > 0;
            assert_eq!(outside, to_middle);
        }
    }

    #[test]
    fn a_shape_can_be_cut_out_of_another() {
        let square = |a: i32, b: i32| vec![[a, a], [b, a], [b, b], [a, b]];
        let [m] = fill(&[square(0, 100)], &[square(90, 110), square(10, 20)], 0, &[0.0])
            .try_into()
            .ok()
            .unwrap();
        assert_eq!(area(&m), 10_000.0 - 100.0 - 100.0);
    }

    #[test]
    fn shapes_join_whichever_way_they_turn() {
        let joined = join(
            [
                vec![[0, 0], [10, 0], [10, 10], [0, 10]],
                vec![[5, 5], [5, 15], [15, 15], [15, 5]],
            ]
            .into_iter(),
        );
        assert_eq!(joined.iter().map(|r| r.len()).collect::<Vec<_>>(), [8]);
    }

    #[test]
    fn less_detail_keeps_the_area() {
        let r = 1e6;
        let circle: Vec<Local> = (0..720)
            .map(|i| (i as f64).to_radians() / 2.0)
            .map(|a| [(r * a.cos()) as i32, (r * a.sin()) as i32])
            .collect();
        let [fine, rough] = fill(&[circle], &[], 0, &[0.0, 5000.0]).try_into().ok().unwrap();
        assert!(rough.vertices.len() * 5 < fine.vertices.len());
        assert!((area(&rough) / area(&fine) - 1.0).abs() < 0.01);
    }
}
