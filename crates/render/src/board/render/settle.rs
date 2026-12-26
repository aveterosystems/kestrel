//! Lets layers, lights and results come and go softly.

use std::sync::Arc;

use ecad_model::*;

use super::{GpuPainting, Renderer};
use crate::{
    board::{Scene, View},
    flat::palette::{BOARD, LIT, THROUGH, VIAS},
    settle::{self, Settle},
};

impl Renderer {
    /// Moves everything on by the time since the last frame. True while anything is on its way.
    pub(super) fn settle(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, view: &View) -> bool {
        let mut settle = Settle::since(&mut self.last, view.time);
        for (i, level) in self.levels.iter_mut().enumerate() {
            let (items, areas) = match i {
                THROUGH | VIAS | BOARD => (1.0, 1.0),
                LIT => (0.0, 0.0),
                _ => view.level(&scene.board, LayerId(i as u8)),
            };
            settle.ease(&mut level[0], items);
            settle.ease(&mut level[1], areas);
        }
        // While there are results no net is lit, unless they let it through.
        let light = view
            .light
            .as_ref()
            .filter(|_| view.painting.as_ref().is_none_or(|p| p.is_glass()));
        settle.show(&mut self.lit_by, light.is_some());
        settle.show(&mut self.chosen_by, light.is_some() || !view.selected.is_empty());
        settle.show(&mut self.ratsnest_by, !view.ratsnest.is_empty());
        self.flagged.settle(&mut settle, &view.flags);
        settle.show(&mut self.painted_by, view.painting.is_some());
        if self.painted_by == 0.0 {
            self.painting = None;
        }
        if self.lit_by == 0.0 {
            self.light = None;
        }
        let new = |p: &&Arc<_>| self.painting.as_ref().is_none_or(|g| !Arc::ptr_eq(&g.painting, p));
        if let Some(painting) = view.painting.as_ref().filter(new) {
            self.painting = Some(GpuPainting::new(device, painting));
        }
        let new = |l: &&Arc<_>| self.light.as_ref().is_none_or(|g| !Arc::ptr_eq(&g.light, l));
        if let Some(light) = light.filter(new) {
            self.light = Some(self.upload_light(device, queue, light, view.time));
        }
        settle.busy || self.front(view) < 1.0 && self.light.is_some()
    }

    /// How far the light has come, from 0 to 1.
    pub(super) fn front(&self, view: &View) -> f32 {
        settle::front(self.light.as_ref().and_then(|l| l.from), view.time)
    }
}
