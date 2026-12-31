//! The main pass: parts, barrels, the sides and the faces of the board, and the cut.

use super::{
    Renderer,
    choose::{Chosen, Run},
    pipelines::Solid,
    room::Room,
    slots::place,
    upload::GpuScene,
};
use crate::{
    board::LayerMode,
    three::{
        frame::{Frame, Plan},
        view::View,
    },
};

/// How many sides a barrel has, as in the shader.
const SIDES: u16 = 20;

/// Corners of a barrel, two for each side.
pub(super) fn around() -> Vec<u16> {
    let side = |i| [0, 2, 3, 0, 3, 1].map(|c| 2 * i + c);
    (0..SIDES).flat_map(side).collect()
}

impl Renderer {
    /// `tubes` is the place of what barrels go by.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_body(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu: &GpuScene,
        view: &View,
        frame: &Frame,
        plan: &Plan,
        chosen: &Chosen,
        tubes: usize,
    ) {
        let Some(room) = &self.room else { return };
        let mut pass = begin(encoder, room, frame.globals.ground);
        let cut = view.cut.is_some() && view.mode != LayerMode::Only;
        let pipelines = &self.pipelines.solid[cut as usize];
        pass.set_bind_group(0, self.globals_bind(0), &[]);
        pass.set_bind_group(1, &room.main, &place(tubes));
        let runs = &chosen.runs;
        let solid = self.parts >= 0.995;
        if solid {
            self.draw_parts(&mut pass, &pipelines.part, runs, false);
        }
        if frame.whole {
            pass.set_pipeline(&pipelines.wall);
            pass.set_vertex_buffer(0, gpu.walls.slice(..));
            pass.draw(0..gpu.scene.walls.len() as u32, 0..1);
        }
        if frame.barrels {
            self.draw_barrels(&mut pass, pipelines, gpu, frame, cut);
        }
        if cut {
            pass.set_pipeline(&pipelines.section);
            pass.draw(0..4, 0..1);
        }
        self.draw_faces(&mut pass, pipelines, gpu, frame, plan);
        if solid {
            self.draw_parts(&mut pass, &pipelines.glass, runs, true);
        }
        for ghosts in [(!solid).then_some(runs), Some(&chosen.ghosts)].into_iter().flatten() {
            // Only the nearest surface of each part shows, or its insides would make a muddle.
            self.draw_parts(&mut pass, &pipelines.hidden, ghosts, false);
            self.draw_parts(&mut pass, &pipelines.ghost, ghosts, false);
        }
        self.draw_veils(&mut pass, &room.main);
    }

    /// Those surfaces of parts that are clear, or all others.
    fn draw_parts(&self, pass: &mut wgpu::RenderPass, with: &wgpu::RenderPipeline, runs: &[Run], clear: bool) {
        pass.set_pipeline(with);
        pass.set_vertex_buffer(1, self.instances.buffer.slice(..));
        for run in runs {
            let part = run.shape.shape.levels[run.level][clear as usize].clone();
            if !part.is_empty() {
                pass.set_vertex_buffer(0, run.shape.corners.slice(..));
                pass.set_index_buffer(run.shape.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(part, 0, run.instances.clone());
            }
        }
    }

    fn draw_barrels(&self, pass: &mut wgpu::RenderPass, with: &Solid, gpu: &GpuScene, frame: &Frame, cut: bool) {
        let draw = |pass: &mut wgpu::RenderPass, holes: &wgpu::Buffer, count: u32| {
            pass.set_vertex_buffer(0, holes.slice(..));
            pass.draw_indexed(0..6 * SIDES as u32, 0, 0..count);
        };
        pass.set_index_buffer(self.around.slice(..), wgpu::IndexFormat::Uint16);
        pass.set_pipeline(&with.tube);
        if frame.whole {
            draw(pass, &gpu.holes, gpu.scene.open);
        } else {
            draw(pass, &self.in_view.buffer, self.in_view.len);
        }
        if cut && frame.whole {
            // Vias are covered, so they only show where the cut opens them.
            draw(pass, &self.near_cut.buffer, self.near_cut.len);
        }
        if let Some(light) = &self.light {
            pass.set_pipeline(&with.lit_tube);
            draw(pass, &light.shown.buffer, light.shown.len);
        }
    }

    fn draw_faces(&self, pass: &mut wgpu::RenderPass, with: &Solid, gpu: &GpuScene, frame: &Frame, plan: &Plan) {
        let results = self.results.as_ref().map_or(&self.no_results, |r| &r.bind);
        let apart = frame.globals.counts[2] >= 1.0;
        pass.set_pipeline(if apart { &with.sheet } else { &with.face });
        pass.set_bind_group(2, results, &[]);
        pass.set_vertex_buffer(0, gpu.face.slice(..));
        pass.set_vertex_buffer(1, self.faces.buffer.slice(..));
        pass.set_index_buffer(gpu.face_indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..gpu.scene.face.1.len() as u32, 0, 0..plan.faces.len() as u32);
    }
}

fn begin<'a>(encoder: &'a mut wgpu::CommandEncoder, room: &Room, ground: [f32; 4]) -> wgpu::RenderPass<'a> {
    let [r, g, b, _] = ground.map(f64::from);
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("3D"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &room.colour,
            depth_slice: None,
            resolve_target: Some(&room.picture),
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                store: wgpu::StoreOp::Discard,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: &room.depth,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0.0),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}
