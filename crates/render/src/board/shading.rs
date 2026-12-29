//! The room that things on the board ask a track to leave, which is shaded while one is laid.

use std::sync::Arc;

use ecad_model::Point;

use crate::{
    flat::prims::{Class, Prim},
    geometry::{Solid, edges},
    mesh::{self, Local, Vertex, local},
};

/// The room round many things as one shape, whose overlaps don't add up. Make it on a background thread.
#[derive(Debug)]
pub struct Shading {
    pub(crate) origin: Point,
    pub(crate) prims: Vec<Prim>,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
}

impl Shading {
    /// Each solid with everything that is no further from it than its distance in nanometres. `origin` is a place
    /// near them all.
    pub fn new(origin: Point, solids: impl IntoIterator<Item = (Solid, f64)>) -> Self {
        Self::of(Class::Graphic, origin, solids)
    }

    /// The same for solids of a class, as the corners of pads may be drawn square.
    pub(crate) fn of(class: Class, origin: Point, solids: impl IntoIterator<Item = (Solid, f64)>) -> Self {
        let mut out = Self {
            origin,
            prims: vec![],
            vertices: vec![],
            indices: vec![],
        };
        for (solid, by) in solids {
            out.add(class, solid, by);
        }
        out
    }

    fn add(&mut self, class: Class, solid: Solid, by: f64) {
        let grown = match solid {
            Solid::Line { a, b, r } => Solid::Line { a, b, r: r + by },
            Solid::Box { c, half, r, angle } => Solid::Box {
                c,
                half: (half.0 + by, half.1 + by),
                r: r + by,
                angle,
            },
            Solid::Poly(rings) => return self.add_area(&rings, by),
            mut arc @ Solid::Arc { .. } => {
                if let Solid::Arc { r, .. } = &mut arc {
                    *r += by;
                }
                arc
            }
        };
        self.prims.extend(Prim::new(&grown, class, 0, self.origin));
    }

    /// The inside as triangles, and a wide line along every side.
    fn add_area(&mut self, rings: &[Vec<Point>], by: f64) {
        for (a, b) in rings.iter().flat_map(|ring| edges(ring)) {
            let side = Solid::Line { a, b, r: by };
            self.prims.extend(Prim::new(&side, Class::Graphic, 0, self.origin));
        }
        let rings: Vec<Vec<Local>> = rings
            .iter()
            .map(|ring| ring.iter().map(|&p| local(p, self.origin)).collect())
            .collect();
        for mesh in mesh::fill(&rings, &[], 0, &[0.0]) {
            let first = self.vertices.len() as u32;
            self.vertices.extend(mesh.vertices);
            self.indices.extend(mesh.indices.iter().map(|i| i + first));
        }
    }
}

/// How a [`Shading`] shows. Two are equal when they show the same one in the same way.
#[derive(Clone, Debug)]
pub struct Shade {
    pub room: Arc<Shading>,
    /// Where it is strongest, and how many pixels from there it is gone. `None` shows all of it.
    pub near: Option<(Point, f32)>,
    /// From 0 to 1.
    pub strength: f32,
}

impl PartialEq for Shade {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.room, &other.room) && (self.near, self.strength) == (other.near, other.strength)
    }
}
