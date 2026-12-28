//! Triangles that close as a solid of flat faces, as few as there are planes, so that mechanical CAD measures and cuts
//! it like one that was drawn there.

use std::collections::{HashMap, HashSet};

use glam::DVec3;

use super::records::{Records, list};

/// Corners closer than this, in millimetres, are one, and a corner this near an edge lies on it.
const WELD: f64 = 2e-5;

/// A plane, rounded, with all that lies in it and faces the same way.
type Plane = ([i64; 3], i64);
type Edge = (usize, usize);

/// Writes the solid, and gives its number. `None` when the triangles leave a gap.
pub(super) fn solid(records: &mut Records, triangles: &[[DVec3; 3]]) -> Option<u32> {
    let (corners, faces) = welded(triangles);
    let mut planes: Vec<(DVec3, Vec<Edge>)> = vec![];
    let mut known: HashMap<Plane, usize> = HashMap::new();
    for face in &faces {
        let [a, b, c] = face.map(|i| corners[i]);
        let normal = (b - a).cross(c - a).normalize();
        let at = plane_of(normal, a, &mut known, &mut planes);
        planes[at].1.extend(edges_of(face, &corners));
    }
    let mut outlines: Vec<(DVec3, Vec<Vec<usize>>)> = vec![];
    for (normal, edges) in planes {
        outlines.push((normal, loops(uncovered(&edges), normal, &corners)?));
    }
    let plain = straight(&outlines, &corners);
    for ring in outlines.iter_mut().flat_map(|(_, rings)| rings) {
        ring.retain(|i| !plain.contains(i));
    }
    is_closed(&outlines).then(|| write(records, &outlines, &corners))
}

/// The corners that differ, and the triangles that have an area by them.
fn welded(triangles: &[[DVec3; 3]]) -> (Vec<DVec3>, Vec<[usize; 3]>) {
    let mut corners: Vec<DVec3> = vec![];
    let mut near: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    let cell = |p: DVec3| (p / 0.01).floor().as_i64vec3().to_array();
    let mut find = |p: DVec3| {
        let ([low, high], mut found) = ([cell(p - WELD), cell(p + WELD)], None);
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                for z in low[2]..=high[2] {
                    let all = near.get(&[x, y, z]).into_iter().flatten();
                    found = found.or_else(|| all.copied().find(|i| corners[*i].distance(p) <= WELD));
                }
            }
        }
        found.unwrap_or_else(|| {
            corners.push(p);
            near.entry(cell(p)).or_default().push(corners.len() - 1);
            corners.len() - 1
        })
    };
    let all: Vec<[usize; 3]> = triangles.iter().map(|t| t.map(&mut find)).collect();
    let has_area = |t: &[usize; 3]| {
        let [a, b, c] = t.map(|i| corners[i]);
        let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
        t[0] != t[1] && t[1] != t[2] && t[2] != t[0] && (b - a).cross(c - a).length() > WELD * longest
    };
    let faces = all.into_iter().filter(has_area).collect();
    (corners, faces)
}

fn plane_of(
    normal: DVec3,
    at: DVec3,
    known: &mut HashMap<Plane, usize>,
    planes: &mut Vec<(DVec3, Vec<Edge>)>,
) -> usize {
    let key = (
        (normal * 1e3).round().as_i64vec3().to_array(),
        (normal.dot(at) * 1e3).round() as i64,
    );
    // One that was rounded the other way is still the same plane.
    let mut beside = (-1..=1).map(|by| (key.0, key.1 + by));
    let found = beside.find_map(|key| known.get(&key).copied());
    *known.entry(key).or_insert_with(|| {
        found.unwrap_or_else(|| {
            planes.push((normal, vec![]));
            planes.len() - 1
        })
    })
}

/// The edges of a triangle, divided where a corner of another lies on them.
fn edges_of(face: &[usize; 3], corners: &[DVec3]) -> Vec<Edge> {
    let mut all = vec![];
    for (from, to) in [(face[0], face[1]), (face[1], face[2]), (face[2], face[0])] {
        let (a, b) = (corners[from], corners[to]);
        let (way, long) = ((b - a).normalize(), a.distance(b));
        let (low, high) = (a.min(b) - WELD, a.max(b) + WELD);
        let between = corners.iter().enumerate().filter_map(|(i, p)| {
            if p.cmplt(low).any() || p.cmpgt(high).any() {
                return None;
            }
            let along = (p - a).dot(way);
            let is_on = along > WELD && along < long - WELD && (a + way * along).distance(*p) <= 2.0 * WELD;
            is_on.then_some((along, i))
        });
        let mut between: Vec<(f64, usize)> = between.collect();
        between.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut last = from;
        for next in between.into_iter().map(|(_, i)| i).chain([to]) {
            all.push((last, next));
            last = next;
        }
    }
    all
}

/// The edges that no neighbour in the same plane runs back along.
fn uncovered(edges: &[Edge]) -> Vec<Edge> {
    let mut count: HashMap<Edge, i32> = HashMap::new();
    for (a, b) in edges {
        *count.entry((*a, *b)).or_default() += 1;
    }
    let mut left = vec![];
    for (a, b) in edges {
        let back = count.get(&(*b, *a)).copied().unwrap_or(0);
        if back > 0 {
            continue;
        }
        left.push((*a, *b));
    }
    left
}

/// Joins edges into rings. Where several meet in one corner the sharpest turn to the left keeps two faces apart that
/// only touch there.
fn loops(edges: Vec<Edge>, normal: DVec3, corners: &[DVec3]) -> Option<Vec<Vec<usize>>> {
    let mut from: HashMap<usize, Vec<usize>> = HashMap::new();
    for (a, b) in &edges {
        from.entry(*a).or_default().push(*b);
    }
    let mut rings = vec![];
    for (first, _) in &edges {
        while let Some(second) = from.get_mut(first).and_then(Vec::pop) {
            let mut ring = vec![*first, second];
            loop {
                let (before, at) = (ring[ring.len() - 2], ring[ring.len() - 1]);
                if at == *first {
                    ring.pop();
                    break;
                }
                let way = corners[at] - corners[before];
                let turn = |next: usize| {
                    let on = corners[next] - corners[at];
                    way.cross(on).dot(normal).atan2(way.dot(on))
                };
                let next = from.get_mut(&at)?;
                let best = (0..next.len()).max_by(|a, b| turn(next[*a]).total_cmp(&turn(next[*b])))?;
                ring.push(next.swap_remove(best));
            }
            rings.push(ring);
        }
    }
    Some(rings)
}

/// Corners in the middle of a straight edge, which no other edge needs.
fn straight(outlines: &[(DVec3, Vec<Vec<usize>>)], corners: &[DVec3]) -> HashSet<usize> {
    let mut beside: HashMap<usize, HashSet<usize>> = HashMap::new();
    for ring in outlines.iter().flat_map(|(_, rings)| rings) {
        for (i, at) in ring.iter().enumerate() {
            let (before, after) = (ring[(i + ring.len() - 1) % ring.len()], ring[(i + 1) % ring.len()]);
            beside.entry(*at).or_default().extend([before, after]);
        }
    }
    let is_straight = |(at, others): (&usize, &HashSet<usize>)| {
        let others: Vec<usize> = others.iter().copied().collect();
        let [a, b] = others[..] else { return None };
        let (one, other) = (corners[a] - corners[*at], corners[b] - corners[*at]);
        let is_on = one.dot(other) < 0.0 && one.normalize().cross(other.normalize()).length() < 1e-4;
        is_on.then_some(*at)
    };
    beside.iter().filter_map(is_straight).collect()
}

/// Whether each edge has a face on both sides.
fn is_closed(outlines: &[(DVec3, Vec<Vec<usize>>)]) -> bool {
    let mut count: HashMap<Edge, i32> = HashMap::new();
    let rings = outlines.iter().flat_map(|(_, rings)| rings);
    for (a, b) in rings.flat_map(|ring| ring_edges(ring)) {
        *count.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
    }
    !count.is_empty() && count.values().all(|sum| *sum == 0)
}

fn ring_edges(ring: &[usize]) -> impl Iterator<Item = Edge> + '_ {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1))
}

/// Twice the area of a ring, below zero for one that goes round a hole.
fn area(ring: &[usize], normal: DVec3, corners: &[DVec3]) -> f64 {
    ring_edges(ring)
        .map(|(a, b)| corners[a].cross(corners[b]))
        .sum::<DVec3>()
        .dot(normal)
}

/// Whether a corner of `hole` is inside `ring`, both in the plane across `normal`.
fn is_inside(hole: &[usize], ring: &[usize], normal: DVec3, corners: &[DVec3]) -> bool {
    let across = normal.any_orthonormal_vector();
    let up = normal.cross(across);
    let flat = |i: usize| [corners[i].dot(across), corners[i].dot(up)];
    let Some(at) = hole.iter().find(|i| !ring.contains(i)) else {
        return true;
    };
    let [x, y] = flat(*at);
    let crossed = ring_edges(ring).filter(|(a, b)| {
        let ([ax, ay], [bx, by]) = (flat(*a), flat(*b));
        (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax)
    });
    crossed.count() % 2 == 1
}

fn write(records: &mut Records, outlines: &[(DVec3, Vec<Vec<usize>>)], corners: &[DVec3]) -> u32 {
    let mut vertices: HashMap<usize, u32> = HashMap::new();
    let mut edges: HashMap<Edge, u32> = HashMap::new();
    let mut faces = vec![];
    for (normal, rings) in outlines {
        let rings: Vec<&Vec<usize>> = rings.iter().filter(|ring| ring.len() > 2).collect();
        let (outer, holes): (Vec<_>, Vec<_>) = rings.iter().partition(|ring| area(ring, *normal, corners) > 0.0);
        let mut whole: Vec<Vec<&Vec<usize>>> = outer.into_iter().map(|ring| vec![ring]).collect();
        // The smallest first, so that a hole goes to the face it is in and not to one round that.
        whole.sort_by(|a, b| area(a[0], *normal, corners).total_cmp(&area(b[0], *normal, corners)));
        for hole in holes {
            if let Some(face) = whole.iter_mut().find(|face| is_inside(hole, face[0], *normal, corners)) {
                face.push(hole);
            }
        }
        for face in whole {
            let mut bounds = vec![];
            for ring in &face {
                let mut sides = vec![];
                for (a, b) in ring_edges(ring) {
                    let [low, high] = [a.min(b), a.max(b)].map(|i| {
                        let made = *vertices.entry(i).or_insert_with(|| records.vertex(corners[i]));
                        (made, corners[i])
                    });
                    let key = (a.min(b), a.max(b));
                    let edge = *edges.entry(key).or_insert_with(|| records.line_edge(low, high));
                    sides.push((edge, a < b));
                }
                bounds.push(sides);
            }
            let at = corners[face[0][0]];
            let plane = records.axis(at, *normal, corners[face[0][1]] - at);
            faces.push(records.flat_face(plane, &bounds));
        }
    }
    let shell = records.add(&format!("CLOSED_SHELL('',{})", list(&faces)));
    records.add(&format!("MANIFOLD_SOLID_BREP('',#{shell})"))
}
