//! Lets light, results and parts come and go softly.

use std::sync::Arc;

use super::{FAINT, GHOST, Renderer};
use crate::{
    board::{LayerMode, render::GpuPainting},
    settle::{self, Settle},
    three::{scene::Scene, view::View},
};

impl Renderer {
    /// Moves everything on by the time since the last frame. True while anything is on its way.
    pub(super) fn settle(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, view: &View) -> bool {
        let mut settle = Settle::since(&mut self.clock, view.time);
        // While there are results, no net is lit.
        let light = view
            .light
            .as_ref()
            .filter(|_| view.painting.as_ref().is_none_or(|p| p.is_glass()));
        settle.show(&mut self.lit_by, light.is_some());
        settle.show(&mut self.painted_by, view.painting.is_some());
        settle.ease(&mut self.parts, solidity(view));
        if self.lit_by == 0.0 {
            self.light = None;
        }
        if self.painted_by == 0.0 {
            (self.painting, self.results) = (None, None);
        }
        let new = |p: &&Arc<_>| self.painting.as_ref().is_none_or(|g| !Arc::ptr_eq(&g.painting, p));
        if let Some(painting) = view.painting.as_ref().filter(new) {
            self.painting = Some(GpuPainting::new(device, painting));
        }
        let new = |l: &&Arc<_>| self.light.as_ref().is_none_or(|g| !Arc::ptr_eq(&g.light, l));
        if let Some(light) = light.filter(new) {
            self.light = Some(self.upload_light(device, queue, scene, light, view.time));
        }
        settle.busy || self.front(view) < 1.0 && self.light.is_some()
    }

    /// How far the light has come, from 0 to 1.
    pub(super) fn front(&self, view: &View) -> f32 {
        settle::front(self.light.as_ref().and_then(|l| l.from), view.time)
    }
}

/// How solid parts should be. They step back for what is lit and for results.
fn solidity(view: &View) -> f32 {
    let most = if view.painting.is_some() {
        FAINT
    } else if view.light.is_some() {
        GHOST
    } else {
        1.0
    };
    if view.mode == LayerMode::Only {
        0.0
    } else {
        view.parts.clamp(0.0, 1.0).min(most)
    }
}
