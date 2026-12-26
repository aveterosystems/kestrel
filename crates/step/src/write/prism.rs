//! A flat shape with holes, raised between two heights into a solid of flat faces: the board's body, and its copper
//! and printing.

use glam::{DVec2, DVec3};

use super::records::{Records, list};

/// Corners closer than this, in millimetres, are one.
const SAME: f64 = 1e-6;

/// Writes the solid, and gives its number. `rings` are the outside and then its holes, in millimetres, either way
/// round. `None` when the outside has no area.
pub(super) fn prism(records: &mut Records, rings: &[Vec<[f64; 2]>], [bottom, top]: [f64; 2]) -> Option<u32> {
    let rings = tidy(rings)?;
    let mut faces = vec![];
    let mut top_loops = vec![];
    let mut bottom_loops = vec![];
    for ring in &rings {
        let n = ring.len();
        let at = |p: DVec2, z: f64| DVec3::new(p.x, p.y, z);
        let lower: Vec<(u32, DVec3)> = ring
            .iter()
            .map(|p| (records.vertex(at(*p, bottom)), at(*p, bottom)))
            .collect();
        let upper: Vec<(u32, DVec3)> = ring
            .iter()
            .map(|p| (records.vertex(at(*p, top)), at(*p, top)))
            .collect();
        let next = |i: usize| (i + 1) % n;
        let low: Vec<u32> = (0..n).map(|i| records.line_edge(lower[i], lower[next(i)])).collect();
        let high: Vec<u32> = (0..n).map(|i| records.line_edge(upper[i], upper[next(i)])).collect();
        let rise: Vec<u32> = (0..n).map(|i| records.line_edge(lower[i], upper[i])).collect();
        for i in 0..n {
            let (a, b) = (ring[i], ring[next(i)]);
            let along = (b - a).normalize();
            // Material is on the left of every ring once tidied, so outwards is to the right.
            let out = DVec3::new(along.y, -along.x, 0.0);
            let plane = records.axis(at(a, bottom), out, DVec3::new(along.x, along.y, 0.0));
            let edges = vec![
                (low[i], true),
                (rise[next(i)], true),
                (high[i], false),
                (rise[i], false),
            ];
            faces.push(records.flat_face(plane, &[edges]));
        }
        top_loops.push(high.iter().map(|e| (*e, true)).collect());
        bottom_loops.push(low.iter().rev().map(|e| (*e, false)).collect());
    }
    let up = records.axis(DVec3::new(0.0, 0.0, top), DVec3::Z, DVec3::X);
    faces.push(records.flat_face(up, &top_loops));
    let down = records.axis(DVec3::new(0.0, 0.0, bottom), -DVec3::Z, DVec3::X);
    faces.push(records.flat_face(down, &bottom_loops));
    let shell = records.add(&format!("CLOSED_SHELL('',{})", list(&faces)));
    Some(records.add(&format!("MANIFOLD_SOLID_BREP('',#{shell})")))
}

/// The rings without repeated corners, the outside anticlockwise and the holes clockwise, so that the material is
/// always on the left. Holes with no area are dropped.
fn tidy(rings: &[Vec<[f64; 2]>]) -> Option<Vec<Vec<DVec2>>> {
    let mut out = vec![];
    for (i, ring) in rings.iter().enumerate() {
        let mut points: Vec<DVec2> = vec![];
        for p in ring.iter().map(|p| DVec2::from_array(*p)) {
            if points.last().is_none_or(|last| last.distance(p) > SAME) {
                points.push(p);
            }
        }
        while points.len() > 1 && points[0].distance(points[points.len() - 1]) <= SAME {
            points.pop();
        }
        let area = twice_area(&points);
        if points.len() < 3 || area.abs() < SAME * SAME {
            if i == 0 {
                return None;
            }
            continue;
        }
        if (area > 0.0) != (i == 0) {
            points.reverse();
        }
        out.push(points);
    }
    Some(out)
}

fn twice_area(ring: &[DVec2]) -> f64 {
    let pairs = ring.iter().zip(ring.iter().cycle().skip(1));
    pairs.map(|(a, b)| a.perp_dot(*b)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_turn_so_that_material_is_on_the_left() {
        let square = |s: f64| vec![[0.0, 0.0], [0.0, s], [s, s], [s, 0.0], [0.0, 0.0]];
        let hole = vec![[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]];
        let rings = tidy(&[square(4.0), hole, vec![[0.0, 0.0], [1.0, 1.0]]]).unwrap();
        assert_eq!(rings.len(), 2);
        assert_eq!(rings[0].len(), 4);
        assert!(twice_area(&rings[0]) > 0.0 && twice_area(&rings[1]) < 0.0);
        assert!(tidy(&[vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]]).is_none());
    }
}
