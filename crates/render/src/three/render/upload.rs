//! Copies scenes and lights to the graphics card.

use std::{collections::HashMap, sync::Arc};

use ecad_model::*;
use ecad_step::Mesh;
use glam::{DAffine3, DVec3};
use rayon::prelude::*;

use super::Renderer;
use crate::{
    board::{GpuScene as FlatGpu, Light},
    gpu::{Stream, buffer},
    three::{
        generic::Generic,
        parts::{GpuShape, Library, Progress, Shapes},
        render::block_place,
        scene::{Hole, Scene, VIA},
        shape::Shape,
    },
};

const VERTEX: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX;
const INDEX: wgpu::BufferUsages = wgpu::BufferUsages::INDEX;

/// A scene copied to the graphics card, with its parts as they arrive.
pub struct GpuScene {
    /// What it was copied from.
    pub scene: Arc<Scene>,
    pub(super) flat: Arc<FlatGpu>,
    pub(super) face: wgpu::Buffer,
    pub(super) face_indices: wgpu::Buffer,
    pub(super) walls: wgpu::Buffer,
    pub(super) holes: wgpu::Buffer,
    pub(in crate::three) block: Arc<GpuShape>,
    /// For each part, Kestrel's own model for when its own cannot be shown.
    pub(in crate::three) generic: Vec<Option<StandIn>>,
    pub(super) shapes: Arc<Shapes>,
}

/// What stands for a part: a shape, where it stands, and which run of Kestrel's own it is in, if it is one.
pub(in crate::three) type StandsIn = (Arc<GpuShape>, DAffine3, Option<usize>);

/// Kestrel's own model of a part on the graphics card, and where it stands.
pub(in crate::three) struct StandIn {
    pub shape: Arc<GpuShape>,
    pub to: DAffine3,
    /// Parts of one package share a shape, and this tells which.
    pub group: usize,
}

impl GpuScene {
    /// Can run on a background thread. `flat` is what the 2D canvas draws, and both share its buffers.
    pub fn new(device: &wgpu::Device, scene: Arc<Scene>, flat: Arc<FlatGpu>) -> Self {
        let block = Shape::block([0.0; 3], [1.0; 3], [0.42, 0.44, 0.47, 1.0]);
        Self {
            face: buffer(device, &scene.face.0, VERTEX),
            face_indices: buffer(device, &scene.face.1, INDEX),
            walls: buffer(device, &scene.walls, VERTEX),
            holes: buffer(device, &scene.holes, VERTEX),
            block: Arc::new(GpuShape::new(device, block)),
            generic: stand_ins(device, &scene),
            shapes: Arc::default(),
            scene,
            flat,
        }
    }

    /// Starts to read the parts' models in the background. The board can be drawn meanwhile, and parts appear as
    /// they arrive. `wake` runs on another thread each time there is something new to draw.
    pub fn load(&mut self, device: &wgpu::Device, library: Library, wake: impl Fn() + Send + Sync + 'static) {
        self.shapes = Shapes::load(device, library, &self.scene.models, wake);
    }

    /// How many models are there and which could not be read.
    pub fn progress(&self) -> Progress {
        self.shapes.progress()
    }

    /// How high a part stands above the face it is mounted on, in nanometres. [`Scene::faces`] has the height of that.
    /// `None` without a model, or until it is there. Kestrel's own model counts where the part's is missing.
    pub fn height(&self, part: u32) -> Option<f64> {
        let below = self.scene.flat.board.footprints.get(part as usize)?.side == Side::Bottom;
        let face = self.scene.stack.faces()[below as usize];
        let shapes = self.shapes();
        let own = self.scene.placed.iter().filter(|p| p.part == part);
        let mut shapes: Vec<_> = own
            .filter_map(|p| Some((shapes.get(p.model as usize)?.clone()?, p.to)))
            .collect();
        if shapes.is_empty() {
            let stand_in = self.stand_ins().into_iter().nth(part as usize).flatten();
            shapes.extend(stand_in.filter(|s| s.2.is_some()).map(|(shape, to, _)| (shape, to)));
        }
        let heights = shapes.iter().flat_map(|(s, to)| {
            let corners = s.shape.corners.iter();
            corners.map(|c| to.transform_point3(DVec3::from(s.shape.place(c).map(f64::from))).z)
        });
        let up = |z: f64| (if below { face - z } else { z - face }) * MM as f64;
        heights.map(up).reduce(f64::max)
    }

    /// Bytes on the graphics card, without what is shared with the 2D canvas.
    pub fn bytes(&self) -> u64 {
        let own = [&self.face, &self.face_indices, &self.walls, &self.holes].map(|b| b.size());
        let shapes = self.shapes();
        let shapes = shapes.iter().flatten().map(|s| s.corners.size() + s.indices.size());
        own.iter().sum::<u64>() + shapes.sum::<u64>()
    }

    /// The shape of each model, once it is there.
    pub(in crate::three) fn shapes(&self) -> Vec<Option<Arc<GpuShape>>> {
        self.shapes.ready()
    }

    /// What stands for each part whose own model is not there: Kestrel's own, or else a plain block that lets the
    /// board show through. `None` for a part that has its model, or names none.
    pub(in crate::three) fn stand_ins(&self) -> Vec<Option<StandsIn>> {
        let shapes = self.shapes();
        let mut has = vec![false; self.scene.flat.board.footprints.len()];
        for p in self
            .scene
            .placed
            .iter()
            .filter(|p| matches!(shapes.get(p.model as usize), Some(Some(_))))
        {
            has[p.part as usize] = true;
        }
        let one = |(i, has): (usize, bool)| match self.generic.get(i)? {
            _ if has => None,
            Some(own) => Some((own.shape.clone(), own.to, Some(own.group))),
            None => Some((self.block.clone(), block_place(&self.scene, i as u32)?, None)),
        };
        has.into_iter().enumerate().map(one).collect()
    }

    /// Kestrel's own model of a part, if its own is not there and its package is known.
    pub fn generic(&self, part: u32) -> Option<&Generic> {
        let stands_in = self.stand_ins().get(part as usize)?.as_ref()?.2.is_some();
        stands_in.then(|| self.scene.generic.get(part as usize)?.as_ref().map(|(g, _)| g))?
    }

    /// The parts that a plain block stands for, as places in the board's footprints.
    pub fn blocks(&self) -> Vec<u32> {
        let all = self.stand_ins().into_iter().enumerate();
        all.filter_map(|(i, s)| s.filter(|s| s.2.is_none()).map(|_| i as u32))
            .collect()
    }
}

/// Puts Kestrel's own models on the graphics card, one shape for each package that differs.
fn stand_ins(device: &wgpu::Device, scene: &Scene) -> Vec<Option<StandIn>> {
    let meshes = scene.generic.par_iter().map(|g| {
        let (generic, to) = g.as_ref()?;
        let mesh = generic.mesh();
        Some((bits(&mesh), mesh, *to))
    });
    let meshes: Vec<_> = meshes.collect();
    let mut known: HashMap<Vec<u32>, (Arc<GpuShape>, usize)> = HashMap::new();
    let mut one = |(key, mesh, to): (Vec<u32>, Mesh, DAffine3)| {
        let next = known.len();
        let (shape, group) = match known.get(&key) {
            Some(found) => found.clone(),
            None => {
                let shape = Arc::new(GpuShape::new(device, Shape::built(&mesh)?));
                known.insert(key, (shape.clone(), next));
                (shape, next)
            }
        };
        Some(StandIn { shape, to, group })
    };
    meshes.into_iter().map(|m| m.and_then(&mut one)).collect()
}

/// All that a mesh draws, to tell quickly whether two are the same.
fn bits(mesh: &Mesh) -> Vec<u32> {
    let mut bits = vec![];
    for piece in &mesh.pieces {
        bits.extend([piece.vertices.len() as u32, piece.indices.len() as u32]);
        bits.extend(piece.colour.map(f32::to_bits));
        bits.extend(
            piece
                .vertices
                .iter()
                .flat_map(|v| [v.at, v.normal])
                .flatten()
                .map(f32::to_bits),
        );
        bits.extend(&piece.indices);
    }
    bits
}

/// A lit net on the graphics card.
pub(super) struct GpuLight {
    pub light: Arc<Light>,
    /// When it was first drawn.
    pub from: Option<f64>,
    pub prims: wgpu::Buffer,
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub holes: Vec<Hole>,
    /// Those in view.
    pub shown: Stream,
    /// For the picture, and for the rows along the cut.
    pub binds: [wgpu::BindGroup; 2],
}

impl GpuLight {
    /// Where the camera's centre is in the grid of distances, and how much of it one millimetre is.
    pub fn field(&self, centre: [f64; 3]) -> Option<[f32; 4]> {
        let field = self.light.field.as_ref()?;
        let wide = field.size.map(|n| field.square as f64 * n as f64);
        Some([
            ((centre[0] - field.min.x as f64) / wide[0]) as f32,
            ((centre[1] - field.min.y as f64) / wide[1]) as f32,
            (MM as f64 / wide[0]) as f32,
            (MM as f64 / wide[1]) as f32,
        ])
    }
}

impl Renderer {
    pub(super) fn upload_light(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        light: &Arc<Light>,
        from: Option<f64>,
    ) -> GpuLight {
        let field = light.field(device, queue);
        let is_lit = |h: &&Hole| light.nets.contains(&NetId(h.net & !VIA)) && h.plating > 0.0;
        let bind = |globals| self.layouts.bind_globals(device, globals, &self.sampler, &field);
        GpuLight {
            from,
            prims: buffer(device, &light.prims, VERTEX),
            vertices: buffer(device, &light.vertices, VERTEX),
            indices: buffer(device, &light.indices, INDEX),
            holes: scene.holes.iter().filter(is_lit).copied().collect(),
            shown: Stream::new(device),
            binds: self.globals.each_ref().map(bind),
            light: light.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_step::{Piece, Vertex};

    #[test]
    fn only_equal_meshes_share_a_shape() {
        let mesh = |colour: f32, x: f32, indices: &[u32]| {
            let corner = Vertex {
                at: [x, 0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
            };
            let piece = Piece {
                colour: [colour; 4],
                vertices: vec![corner; 3],
                indices: indices.to_vec(),
            };
            bits(&Mesh {
                pieces: vec![piece],
                ..Default::default()
            })
        };
        let first = mesh(0.5, 1.0, &[0, 1, 2]);
        assert_eq!(first, mesh(0.5, 1.0, &[0, 1, 2]));
        for other in [
            mesh(0.6, 1.0, &[0, 1, 2]),
            mesh(0.5, 1.1, &[0, 1, 2]),
            mesh(0.5, 1.0, &[0, 2, 1]),
        ] {
            assert_ne!(first, other);
        }
    }
}
