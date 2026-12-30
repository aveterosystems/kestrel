//! The room that each part takes up, for what is written over the parts.

use ecad_model::*;
use glam::{DAffine3, DVec3, Vec3};

use super::GpuScene;
use crate::three::{camera::Volume, parts::GpuShape};

impl GpuScene {
    /// The box around the models of each part as they stand on the board, or around what stands in for them. `None`
    /// for a part that has none, or whose own are not there yet.
    pub fn boxes(&self) -> Vec<Option<Volume>> {
        let mut out = vec![Volume::EMPTY; self.scene.flat.board.footprints.len()];
        let mut add = |part: usize, shape: &GpuShape, to: &DAffine3| {
            if let Some(room) = out.get_mut(part) {
                *room = room.union(self.boxed(shape, to));
            }
        };
        let shapes = self.shapes();
        for p in &self.scene.placed {
            if let Some(Some(shape)) = shapes.get(p.model as usize) {
                add(p.part as usize, shape, &p.to);
            }
        }
        for (part, stand_in) in self.stand_ins().into_iter().enumerate() {
            if let Some((shape, to, _)) = stand_in {
                add(part, &shape, &to);
            }
        }
        out.into_iter().map(|room| (!room.is_empty()).then_some(room)).collect()
    }

    /// The box around a shape where it stands, in nanometres on the board.
    fn boxed(&self, shape: &GpuShape, to: &DAffine3) -> Volume {
        let [min, max] = [shape.shape.min, shape.shape.max].map(|v| Vec3::from(v).as_dvec3().to_array());
        let from = self.scene.flat.origin;
        let from = DVec3::new(from.x as f64, from.y as f64, 0.0);
        let mut out = Volume::EMPTY;
        for corner in (Volume { min, max }).corners() {
            out.add((to.transform_point3(corner.into()) * MM as f64 + from).to_array());
        }
        out
    }
}
