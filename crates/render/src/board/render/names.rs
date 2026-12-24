//! Names of nets, pads and parts, ready to draw.

use ecad_model::*;

use super::upload::GpuScene;
use crate::{
    board::{View, scene::Hidden},
    flat::Flat,
    gpu::Stream,
};

/// The names of one scene that are in view.
pub(super) struct Names {
    letters: Stream,
    /// Bars over letters.
    bars: Stream,
    /// The picture of letters it was last bound to.
    bind: Option<(wgpu::TextureView, wgpu::BindGroup)>,
}

impl Names {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            letters: Stream::new(device),
            bars: Stream::new(device),
            bind: None,
        }
    }

    /// Lays out the names in view.
    #[allow(clippy::too_many_arguments)]
    pub fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        flat: &Flat,
        gpu: &GpuScene,
        view: &View,
        size: [u32; 2],
        moved: Point,
        hidden: Option<&Hidden>,
    ) {
        let (mut letters, mut bars) = (vec![], vec![]);
        let labels = &gpu.scene.labels;
        labels.frame(&gpu.scene, view, size, moved, hidden, &mut letters, &mut bars);
        self.letters.write(device, queue, &letters);
        self.bars.write(device, queue, &bars);
        if self.bind.as_ref().is_none_or(|b| b.0 != gpu.letters) {
            let bind = flat.bind_letters(device, &gpu.letters);
            self.bind = Some((gpu.letters.clone(), bind));
        }
    }

    /// Draws them with the globals that are bound.
    pub fn draw(&self, pass: &mut wgpu::RenderPass, flat: &Flat) {
        if let Some((_, bind)) = self.bind.as_ref().filter(|_| self.letters.len > 0) {
            pass.set_pipeline(&flat.pipelines.letter);
            pass.set_bind_group(1, bind, &[]);
            pass.set_vertex_buffer(0, self.letters.buffer.slice(..));
            pass.draw(0..4, 0..self.letters.len);
        }
        flat.draw_inks(pass, &self.bars);
    }
}
