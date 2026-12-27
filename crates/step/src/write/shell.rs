//! Triangles as a shell of flat faces, for models that are only triangles, such as Kestrel's own.

use std::collections::HashMap;

use glam::DVec3;

use super::records::{Records, list};
use crate::mesh::Piece;

/// Corners closer than this, in millimetres, are one.
const WELD: f64 = 1e-5;

/// Writes the triangles of one piece as a surface model, and gives its number. `None` when no triangle has an area.
// shortcut: an open shell even where the triangles close, so the model is a surface and not a solid; check that every
// edge has two faces and write a closed shell when a user needs volumes of these models
pub(super) fn shell(records: &mut Records, piece: &Piece) -> Option<u32> {
    let mut corners: HashMap<[i64; 3], (u32, DVec3)> = HashMap::new();
    let mut edges: HashMap<(u32, u32), (u32, [bool; 2])> = HashMap::new();
    let mut faces = vec![];
    for triangle in piece.indices.as_chunks::<3>().0 {
        let at = triangle.map(|i| piece.vertices.get(i as usize).map(|v| DVec3::from(v.at.map(f64::from))));
        let [Some(a), Some(b), Some(c)] = at else { continue };
        let normal = (b - a).cross(c - a);
        if normal.length() < WELD * WELD {
            continue;
        }
        let ids = [a, b, c].map(|p| *corners.entry(key(p)).or_insert_with(|| (records.vertex(p), p)));
        if ids[0].0 == ids[1].0 || ids[1].0 == ids[2].0 || ids[0].0 == ids[2].0 {
            continue;
        }
        let mut sides = vec![];
        for (from, to) in [(ids[0], ids[1]), (ids[1], ids[2]), (ids[2], ids[0])] {
            let low_first = from.0 < to.0;
            let pair = if low_first { (from, to) } else { (to, from) };
            let mut new = || (records.line_edge(pair.0, pair.1), [false; 2]);
            let edge = edges.entry((pair.0.0, pair.1.0)).or_insert_with(&mut new);
            // Where two solids meet, each needs an edge of its own: KiCad drops faces that share one with two others.
            if edge.1[usize::from(low_first)] {
                *edge = new();
            }
            edge.1[usize::from(low_first)] = true;
            sides.push((edge.0, low_first));
        }
        let plane = records.axis(a, normal, b - a);
        faces.push(records.flat_face(plane, &[sides]));
    }
    if faces.is_empty() {
        return None;
    }
    let shell = records.add(&format!("OPEN_SHELL('',{})", list(&faces)));
    Some(records.add(&format!("SHELL_BASED_SURFACE_MODEL('',(#{shell}))")))
}

fn key(p: DVec3) -> [i64; 3] {
    (p / WELD).round().as_i64vec3().to_array()
}
