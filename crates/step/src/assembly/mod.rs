//! What is in the file: solids, where each stands in the assembly, and their colours.
//!
//! `relations` finds which shape is part of which, and `placing` follows them down to every solid.
//! `colours` and `units` read the rest.

mod colours;
mod placing;
mod relations;
mod units;

use std::collections::HashMap;

use glam::DAffine3;

use crate::file::File;
use crate::mesh::Colour;

use placing::{Placed, place_all};
use relations::Relations;

pub use units::angle;

/// A solid or a shell, where it stands and what colour it has.
pub struct Body {
    pub faces: Vec<u32>,
    pub colour: Option<Colour>,
    /// How many millimetres one unit of the file is.
    pub unit: f64,
    /// In the file's units.
    pub places: Vec<DAffine3>,
}

/// Every solid of the file, and the colours of faces that have their own.
pub fn bodies(file: &File) -> (Vec<Body>, HashMap<u32, Colour>) {
    let colours = colours::colours(file);
    let mut placed = place_all(file, &Relations::read(file), &colours);
    if !placed.iter().any(|p| is_solid(file.name(p.item))) {
        // No assembly leads to a solid, so take every solid there is.
        let solids = file.all(is_solid).into_iter();
        placed = solids.map(Placed::alone).collect();
    }
    let mut units: HashMap<u32, f64> = HashMap::new();
    let mut bodies = vec![];
    for Placed {
        item,
        context,
        places,
        colour,
    } in placed
    {
        let mut all = vec![];
        faces(file, item, 0, &mut all);
        if all.is_empty() {
            continue;
        }
        // A shell can have the colour as well as the solid around it.
        let shells = file.any(item).into_iter().filter_map(|v| v.id());
        let own = [item].into_iter().chain(shells).find_map(|i| colours.get(&i).copied());
        bodies.push(Body {
            faces: all,
            colour: own.or(colour),
            unit: *units.entry(context).or_insert_with(|| units::unit(file, Some(context))),
            places,
        });
    }
    (bodies, colours)
}

fn is_solid(name: &str) -> bool {
    matches!(
        name,
        "MANIFOLD_SOLID_BREP" | "BREP_WITH_VOIDS" | "FACETED_BREP" | "SHELL_BASED_SURFACE_MODEL"
    )
}

/// Every face of a solid or a shell.
fn faces(file: &File, id: u32, depth: usize, out: &mut Vec<u32>) {
    let v = file.any(id);
    let lists = match file.name(id) {
        _ if depth > 6 => return,
        "ADVANCED_FACE" | "FACE_SURFACE" => return out.push(id),
        "MANIFOLD_SOLID_BREP" | "FACETED_BREP" => &v[1.min(v.len())..2.min(v.len())],
        // The shells after the first are the hollows inside.
        "BREP_WITH_VOIDS" => &v[1.min(v.len())..],
        "CLOSED_SHELL"
        | "OPEN_SHELL"
        | "CONNECTED_FACE_SET"
        | "SHELL_BASED_SURFACE_MODEL"
        | "FACE_BASED_SURFACE_MODEL"
        | "ORIENTED_CLOSED_SHELL"
        | "ORIENTED_OPEN_SHELL" => &v[1.min(v.len())..],
        _ => return,
    };
    for v in lists {
        for id in v.id().into_iter().chain(v.ids()) {
            faces(file, id, depth + 1, out);
        }
    }
}
