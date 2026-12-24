//! Pictures of results, one for each face that shows some.

use super::{Renderer, pipelines::COVER, slots::place};
use crate::{
    gpu::{begin_clear, canvas, layer_view},
    three::frame::Plan,
};

pub(super) struct Results {
    size: [u32; 2],
    views: Vec<wgpu::TextureView>,
    pub bind: wgpu::BindGroup,
}

impl Results {
    /// How much of the card's memory it takes.
    pub fn bytes(&self) -> u64 {
        self.size[0] as u64 * self.size[1] as u64 * 4 * self.views.len() as u64
    }
}

impl Renderer {
    /// They are `half` the size once several layers show at once, as each needs a picture.
    pub(super) fn make_results(&mut self, device: &wgpu::Device, size: [u32; 2], plan: &Plan, half: bool) {
        let size = if half { size.map(|s| s.div_ceil(2)) } else { size };
        let count = plan.paints.len();
        let fits = |r: &Results| r.size == size && r.views.len() >= count;
        if count == 0 || self.results.as_ref().is_some_and(fits) {
            return;
        }
        let texture = canvas(device, [size[0], size[1], count as u32], COVER);
        self.results = Some(Results {
            size,
            views: (0..count as u32).map(|i| layer_view(&texture, i, 0)).collect(),
            bind: self.layouts.bind_results(device, &texture),
        });
    }

    /// `first` is the place of the first run of squares.
    pub(super) fn draw_results(&self, encoder: &mut wgpu::CommandEncoder, plan: &Plan, first: usize) {
        let (Some(room), Some(results), Some(on)) = (&self.room, &self.results, &self.painting) else {
            return;
        };
        let mut at = first;
        for (paint, target) in plan.paints.iter().zip(&results.views) {
            let mut pass = begin_clear(encoder, target);
            pass.set_pipeline(&self.pipelines.tile);
            pass.set_bind_group(0, &self.binds[0], &[]);
            pass.set_vertex_buffer(0, on.tiles.slice(..));
            for (_, run) in &paint.runs {
                pass.set_bind_group(1, &room.main, &place(at));
                pass.draw(0..4, run.clone());
                at += 1;
            }
        }
    }
}
