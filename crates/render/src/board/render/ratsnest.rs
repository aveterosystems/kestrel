//! Draws the connections that are still to route.

use std::sync::Arc;

use ecad_model::*;

use super::Renderer;
use crate::{
    board::{
        Light, Ratsnest, Scene, View,
        ratsnest::{Connection, of_net},
    },
    colour::{Colour, weaker},
    flat::{marks::line, net_colours::net_bits, palette::Palette, prims::Ink},
    gpu::{Stream, buffer},
    serial::Serial,
};

const WIDTH: f32 = 1.5;
const HALO: f32 = 4.0;

/// Lines that would cover more of the board than this grow fainter, or a board with little routed would be a blank
/// wall from afar. They never fade below the second.
const CROWDED: f32 = 0.12;
const FAINTEST: f32 = 0.25;

/// Connections on the graphics card. They only change with the board, so moving the view costs nothing.
pub(super) struct GpuRatsnest {
    from: Arc<Vec<Connection>>,
    /// The scene and the pixel ratio it was made for.
    made_for: (Serial, f32),
    all: (wgpu::Buffer, u32),
    /// The length of all lines for each bit of the board's area, in 1/nm.
    density: f32,
    /// Those of the lit nets again, to lie over the rest.
    lit: Stream,
    lit_by: Option<Arc<Light>>,
    /// Those that end on something that is being moved. There are few, so they are laid out anew for each picture.
    pulled: Stream,
}

impl GpuRatsnest {
    fn new(device: &wgpu::Device, scene: &Scene, view: &View, made_for: (Serial, f32)) -> Self {
        let colours = [Palette::RouteHalo, Palette::Route];
        let lines = inks(view.ratsnest.lines(), scene.origin, view.pixel_ratio, colours);
        Self {
            from: view.ratsnest.lines().clone(),
            made_for,
            all: (buffer(device, &lines, wgpu::BufferUsages::VERTEX), lines.len() as u32),
            density: density(&view.ratsnest, &scene.outline),
            lit: Stream::new(device),
            lit_by: None,
            pulled: Stream::new(device),
        }
    }

    /// Copies the lines of the lit nets if the light is not the one they were last copied for.
    fn light(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, light: Option<&Arc<Light>>) {
        if self.lit_by.as_ref().map(Arc::as_ptr) == light.map(Arc::as_ptr) {
            return;
        }
        let nets = light.iter().flat_map(|l| &l.nets);
        let lines: Vec<_> = nets.flat_map(|&net| of_net(&self.from, net)).copied().collect();
        let colours = [Palette::LitRouteHalo, Palette::LitRoute];
        let inks = inks(&lines, scene.origin, self.made_for.1, colours);
        self.lit.write(device, queue, &inks);
        self.lit_by = light.cloned();
    }

    /// How strongly all lines show, and how strongly what lies round them. That goes first, as it covers most and
    /// tells faint lines apart least.
    fn strength(&self, view: &View) -> [f32; 2] {
        let covered = self.density * WIDTH * view.pixel_ratio / view.camera.scale as f32;
        let line = (CROWDED / covered.max(CROWDED)).max(FAINTEST);
        [line, (line * 2.0 - 1.0).max(0.0)]
    }
}

impl Renderer {
    /// Copies the connections to the graphics card when they are new, and those of the lit nets when the light is.
    pub(super) fn write_ratsnest(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, view: &View) {
        let made_for = (scene.serial, view.pixel_ratio);
        // Lines that fade away stay, but never over another board.
        if self.ratsnest_by == 0.0 || self.ratsnest.as_ref().is_some_and(|r| r.made_for != made_for) {
            self.ratsnest = None;
        }
        let old = |r: &GpuRatsnest| !Arc::ptr_eq(&r.from, view.ratsnest.lines());
        if !view.ratsnest.is_empty() && self.ratsnest.as_ref().is_none_or(old) {
            self.ratsnest = Some(GpuRatsnest::new(device, scene, view, made_for));
        }
        if let Some(ratsnest) = &mut self.ratsnest {
            ratsnest.light(device, queue, scene, self.light.as_ref().map(|l| &l.light));
            let end = |(at, moves): (Point, bool)| if moves { at + view.pulled } else { at };
            let pulled = view.ratsnest.pulled().iter();
            let lines: Vec<_> = pulled.map(|p| (p.net, end(p.ends[0]), end(p.ends[1]))).collect();
            let colours = [Palette::LitRouteHalo, Palette::LitRoute];
            let inks = inks(&lines, scene.origin, view.pixel_ratio, colours);
            ratsnest.pulled.write(device, queue, &inks);
        }
    }

    /// The colours of the lines and of what lies round them: first of all lines, then of those of the lit nets.
    pub(super) fn ratsnest_colours(&self, view: &View, front: f32) -> [(Palette, Colour); 4] {
        let (ink, ground) = (view.theme.ink, view.theme.ground);
        // They step back just as the copper under them does.
        let kept = self.ratsnest_by * (1.0 - self.back(front));
        let [line, halo] = self.ratsnest.as_ref().map_or([0.0; 2], |r| r.strength(view));
        let pulled = !view.ratsnest.pulled().is_empty();
        let lit = self.ratsnest_by * if pulled { 1.0 } else { self.lit_by };
        [
            (Palette::Route, weaker(ink, kept * line)),
            (Palette::RouteHalo, weaker(ground, kept * halo)),
            (Palette::LitRoute, weaker(ink, lit)),
            (Palette::LitRouteHalo, weaker(ground, lit)),
        ]
    }

    pub(super) fn draw_ratsnest(&self, pass: &mut wgpu::RenderPass, view: &View) {
        let Some(ratsnest) = &self.ratsnest else { return };
        let (lines, count) = &ratsnest.all;
        // What lies round the lines is the first half, which costs time even where it does not show.
        let first = if ratsnest.strength(view)[1] > 0.0 { 0 } else { count / 2 };
        pass.set_pipeline(&self.flat.pipelines.ink);
        pass.set_vertex_buffer(0, lines.slice(..));
        pass.draw(0..4, first..*count);
        self.flat.draw_inks(pass, &ratsnest.lit);
        self.flat.draw_inks(pass, &ratsnest.pulled);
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
        for &(net, a, b) in lines {
            // Two things right above each other still have to be joined, which shows as a dot.
            let dot = if a == b { 4.0 } else { 0.0 };
            line(a, b, origin, colour, (width + dot) * ratio, 0.0, &mut out);
            if let Some(ink) = out.last_mut() {
                ink.prim.bits |= net_bits(net);
            }
        }
    }
    out
}
