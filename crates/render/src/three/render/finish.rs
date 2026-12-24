//! What is picked out, and the last pass, which puts the picture on the target with outlines round that.

use bytemuck::{Pod, Zeroable, bytes_of};

use super::{
    Renderer,
    choose::Chosen,
    slots::{Places, place},
};
use crate::{
    gpu::{begin, begin_clear},
    three::view::View,
};

/// The numbers the last pass goes by.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Last {
    fade: f32,
    encode: f32,
    picked: f32,
    /// How wide outlines are, in pixels.
    line: f32,
    whole: [f32; 4],
}

impl Renderer {
    pub(super) fn write_last(&self, queue: &wgpu::Queue, view: &View, size: [u32; 2], share: u32, picked: bool) {
        let last = Last {
            fade: view.fade.clamp(0.0, 1.0),
            encode: self.encode as u8 as f32,
            picked: picked as u8 as f32,
            line: 2.0 * view.pixel_ratio / share as f32,
            whole: [(size[0] * share) as f32, (size[1] * share) as f32, 0.0, 0.0],
        };
        queue.write_buffer(&self.last, 0, bytes_of(&last));
    }

    /// Draws what is selected or hovered as plain cover, whatever stands in front of it.
    pub(super) fn draw_picked(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &View,
        chosen: &Chosen,
        places: &Places,
    ) {
        let Some(room) = &self.room else { return };
        let Some(target) = &room.picked else { return };
        let mut pass = begin_clear(encoder, target);
        pass.set_bind_group(0, self.globals_bind(0), &[]);
        pass.set_pipeline(&self.pipelines.mark);
        pass.set_vertex_buffer(0, self.marks.buffer.slice(..));
        for (i, mark) in self.marked.iter().flat_map(|m| &m.flat).enumerate() {
            pass.set_bind_group(1, &self.slots.bind, &place(places.marks + i));
            pass.draw(0..4, mark.run.clone());
        }
        pass.set_pipeline(&self.pipelines.solid[view.cut.is_some() as usize].picked);
        pass.set_bind_group(1, &room.main, &place(places.tubes));
        pass.set_vertex_buffer(1, self.instances.buffer.slice(..));
        for run in &chosen.picked {
            pass.set_vertex_buffer(0, run.shape.corners.slice(..));
            pass.set_index_buffer(run.shape.indices.slice(..), wgpu::IndexFormat::Uint32);
            for part in run.shape.shape.levels[run.level].iter().filter(|p| !p.is_empty()) {
                pass.draw_indexed(part.clone(), 0, run.instances.clone());
            }
        }
    }

    pub(super) fn draw_last(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, view: &View) {
        let Some(room) = &self.room else { return };
        let load = if view.fade >= 1.0 {
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
        } else {
            wgpu::LoadOp::Load
        };
        let mut pass = begin(encoder, target, load);
        pass.set_pipeline(&self.pipelines.last);
        pass.set_bind_group(0, &self.binds[0], &[]);
        pass.set_bind_group(1, &room.last, &[]);
        pass.draw(0..3, 0..1);
    }
}
