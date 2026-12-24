//! What is under the pointer, and where on its surface.
//!
//! - `ray`: the line of sight, and where it meets things
//! - `surfaces`: what it meets: parts, the faces of the board, its sides and the cut
//! - `section`: what the face of the cut shows

mod ray;
mod section;
mod surfaces;

use ecad_model::*;
use glam::DVec3;

use crate::{
    board::{self, Item, LayerMode},
    three::{cut::Saw, frame::moved, render::GpuScene, scene::Scene, view::View},
};
use ray::Ray;

/// What was found at a pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// `None` is the board itself.
    pub item: Option<Item>,
    /// In nanometres, x and y as on the board and z up from the middle of it, where [`Camera`](super::Camera) has it too.
    pub at: [f64; 3],
}

/// Something in the line of sight, and how far away it is.
type Found = (f64, Option<Item>);

/// One look through a pixel.
struct Look<'a> {
    gpu: &'a GpuScene,
    scene: &'a Scene,
    view: &'a View,
    size: [u32; 2],
    /// How close to thin copper is close enough, in pixels.
    tolerance: f64,
    ray: Ray,
    saw: Option<Saw>,
    /// As in [`moved`].
    moved: Vec<f64>,
}

impl GpuScene {
    /// What is at a pixel. `tolerance` is how close to thin copper is close enough, in pixels.
    ///
    /// See-through parts are passed over, so that what shows through them can be picked.
    pub fn pick(&self, view: &View, pixel: [f64; 2], size: [u32; 2], tolerance: f64) -> Option<Hit> {
        let look = Look::new(self, view, pixel, size, tolerance);
        let only = view.mode == LayerMode::Only;
        let mut found = vec![];
        if view.parts >= 1.0 && !only && view.light.is_none() && view.painting.is_none() {
            look.parts(&mut found);
        }
        if only || view.spread > 0.0 {
            found.extend(look.sheets());
        } else {
            found.extend(look.outside());
            look.sides(&mut found);
        }
        found.extend(look.cut_face());
        let (t, item) = found.into_iter().reduce(|a, b| if b.0 < a.0 { b } else { a })?;
        let (p, o) = (look.ray.at(t) * MM as f64, self.scene.flat.origin);
        Some(Hit {
            item,
            at: [p.x + o.x as f64, p.y + o.y as f64, p.z],
        })
    }
}

impl<'a> Look<'a> {
    fn new(gpu: &'a GpuScene, view: &'a View, pixel: [f64; 2], size: [u32; 2], tolerance: f64) -> Self {
        let scene = &*gpu.scene;
        let o = scene.flat.origin;
        let (from, way) = view.camera.ray(pixel, size);
        Self {
            gpu,
            scene,
            view,
            size,
            tolerance,
            ray: Ray {
                from: DVec3::new(from[0] - o.x as f64, from[1] - o.y as f64, from[2]) / MM as f64,
                way: DVec3::from(way),
            },
            saw: Saw::new(&scene.flat, view).filter(|_| view.mode != LayerMode::Only),
            moved: moved(&scene.stack, view),
        }
    }

    /// Whether the cut leaves a place standing.
    fn kept(&self, p: DVec3) -> bool {
        self.saw.is_none_or(|saw| saw.beyond(p) <= 1e-9)
    }

    /// Pixels for each nanometre at a place.
    fn scale(&self, p: DVec3) -> f64 {
        let (p, o) = (p * MM as f64, self.scene.flat.origin);
        let there = [p.x + o.x as f64, p.y + o.y as f64, p.z];
        self.view.camera.scale_at(there, self.size)
    }

    fn on_board(&self, p: DVec3) -> Point {
        let nm = |v: f64| (v * MM as f64).round() as Nm;
        self.scene.flat.origin + Point::new(nm(p.x), nm(p.y))
    }

    /// What is on some layers at a place, as in 2D.
    fn flat(&self, layers: LayerSet, p: DVec3, tolerance: f64) -> Option<Item> {
        let scene = &self.scene.flat;
        let camera = crate::Camera {
            centre: [0.0; 2],
            scale: self.scale(p),
            flipped: self.view.camera.axes()[2][2] < 0.0,
        };
        let copper = |l: &LayerId| self.scene.stack.copper.contains(l);
        let mut view = board::View::new(&scene.board, camera);
        view.visible = layers;
        view.active = layers.iter().find(copper).or(layers.iter().next())?;
        view.mode = LayerMode::All;
        scene.pick(&view, self.on_board(p), tolerance).first().copied()
    }
}
