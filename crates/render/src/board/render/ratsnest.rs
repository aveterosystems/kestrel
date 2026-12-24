//! Draws the connections that are still to route.

use std::sync::Arc;

use ecad_model::*;

use super::{Renderer, frame::veil};
use crate::{
    board::{Light, Ratsnest, Scene, View},
    colour::{Colour, weaker},
    flat::{marks::line, palette::Palette, prims::Ink},
    gpu::{Stream, buffer},
};

const WIDTH: f32 = 1.5;
const HALO: f32 = 4.0;

/// Lines that would cover more of the board than this grow fainter, or a board with little routed would be a blank
/// wall from afar. They never fade below the second.
const CROWDED: f32 = 0.12;
const FAINTEST: f32 = 0.25;

/// Connections on the graphics card. They only change with the board, so moving the view costs nothing.
pub(super) struct GpuRatsnest {
    from: Arc<Ratsnest>,
    /// The scene and the pixel ratio it was made for.
    made_for: (usize, f32),
    all: (wgpu::Buffer, u32),
    /// The length of all lines for each bit of the board's area, in 1/nm.
    density: f32,
    /// Those of the lit nets again, to lie over the rest.
    lit: Stream,
    lit_by: Option<Arc<Light>>,
}

impl Renderer {
    /// Copies the connections to the graphics card when they are new, and those of the lit nets when the light is.
    pub(super) fn write_ratsnest(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, view: &View) {
        let made_for = (std::ptr::from_ref(scene) as usize, view.pixel_ratio);
        // Lines that fade away stay, but never over another board.
        if self.ratsnest_by == 0.0 || self.ratsnest.as_ref().is_some_and(|r| r.made_for != made_for) {
            self.ratsnest = None;
        }
        let old = |r: &GpuRatsnest| !Arc::ptr_eq(&r.from, &view.ratsnest);
        if !view.ratsnest.is_empty() && self.ratsnest.as_ref().is_none_or(old) {
            let colours = [Palette::RouteHalo, Palette::Route];
            let lines = inks(view.ratsnest.lines(), scene.origin, view.pixel_ratio, colours);
            self.ratsnest = Some(GpuRatsnest {
                from: view.ratsnest.clone(),
                made_for,
                all: (buffer(device, &lines, wgpu::BufferUsages::VERTEX), lines.len() as u32),
                density: density(&view.ratsnest, &scene.outline),
                lit: Stream::new(device),
                lit_by: None,
            });
        }
        let light = self.light.as_ref().map(|l| &l.light);
        if let Some(ratsnest) = &mut self.ratsnest
            && ratsnest.lit_by.as_ref().map(Arc::as_ptr) != light.map(Arc::as_ptr)
        {
            let nets = light.iter().flat_map(|l| &l.nets);
            let lines: Vec<_> = nets.flat_map(|&net| ratsnest.from.of(net)).copied().collect();
            let colours = [Palette::LitRouteHalo, Palette::LitRoute];
            ratsnest
                .lit
                .write(device, queue, &inks(&lines, scene.origin, view.pixel_ratio, colours));
            ratsnest.lit_by = light.cloned();
        }
    }

    /// The colours of the lines and of what lies round them: first of all lines, then of those of the lit nets.
    pub(super) fn ratsnest_colours(&self, view: &View, front: f32) -> [(Palette, Colour); 4] {
        let (ink, ground) = (view.theme.ink, view.theme.ground);
        // They step back just as the copper under them does.
        let kept = self.ratsnest_by * (1.0 - veil(view, (front * 3.0).min(1.0) * self.lit_by)[3]);
        let covered =
            self.ratsnest.as_ref().map_or(0.0, |r| r.density) * WIDTH * view.pixel_ratio / view.camera.scale as f32;
        let clear = (CROWDED / covered.max(CROWDED)).max(FAINTEST);
        let lit = self.ratsnest_by * self.lit_by;
        [
            (Palette::Route, weaker(ink, kept * clear)),
            (Palette::RouteHalo, weaker(ground, kept * clear * clear)),
            (Palette::LitRoute, weaker(ink, lit)),
            (Palette::LitRouteHalo, weaker(ground, lit)),
        ]
    }

    pub(super) fn draw_ratsnest(&self, pass: &mut wgpu::RenderPass) {
        let Some(ratsnest) = &self.ratsnest else { return };
        pass.set_pipeline(&self.flat.pipelines.ink);
        pass.set_vertex_buffer(0, ratsnest.all.0.slice(..));
        pass.draw(0..4, 0..ratsnest.all.1);
        self.flat.draw_inks(pass, &ratsnest.lit);
    }
}

fn density(ratsnest: &Ratsnest, board: &Rect) -> f32 {
    let long: f64 = ratsnest
        .lines()
        .iter()
        .map(|(_, a, b)| ((b.x - a.x) as f64).hypot((b.y - a.y) as f64))
        .sum();
    let area = (board.max.x - board.min.x) as f64 * (board.max.y - board.min.y) as f64;
    (long / area.max(1.0)) as f32
}

/// Thin lines, and first what lies round all of them, so that none cuts through another.
fn inks(lines: &[(NetId, Point, Point)], origin: Point, ratio: f32, [halo, colour]: [Palette; 2]) -> Vec<Ink> {
    let mut out = Vec::with_capacity(2 * lines.len());
    for (colour, width) in [(halo, HALO), (colour, WIDTH)] {
        for &(_, a, b) in lines {
            // Two things right above each other still have to be joined, which shows as a dot.
            let dot = if a == b { 4.0 } else { 0.0 };
            line(a, b, origin, colour, (width + dot) * ratio, 0.0, &mut out);
        }
    }
    out
}
