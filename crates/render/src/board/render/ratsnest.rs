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

/// Lines are a hint of what is left to do, so they stay behind the copper and the names of the parts.
const WIDTH: f32 = 1.0;
const STRENGTH: f32 = 0.45;
/// Those of the lit nets are to be followed from end to end.
const LIT_WIDTH: f32 = 1.5;
const LIT_HALO: f32 = 4.0;
/// How much wider a dot is than a line.
const DOT: f32 = 4.0;

/// Lines that would cover more of the board than this grow fainter, or a board with little routed would be a blank
/// wall from afar. They never fade below the second.
const CROWDED: f32 = 0.08;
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
        let mut lines = vec![];
        inks(
            view.ratsnest.lines(),
            scene.origin,
            Palette::Route,
            WIDTH * view.pixel_ratio,
            &mut lines,
        );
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
        self.lit
            .write(device, queue, &lit_inks(&lines, scene.origin, self.made_for.1));
        self.lit_by = light.cloned();
    }

    /// How strongly all lines show.
    fn strength(&self, view: &View) -> f32 {
        let covered = self.density * WIDTH * view.pixel_ratio / view.camera.scale as f32;
        (STRENGTH * CROWDED / covered.max(CROWDED)).max(FAINTEST)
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
            let inks = lit_inks(&lines, scene.origin, view.pixel_ratio);
            ratsnest.pulled.write(device, queue, &inks);
        }
    }

    /// The colours of all lines, of those of the lit nets, and of what lies round these.
    pub(super) fn ratsnest_colours(&self, view: &View, front: f32) -> [(Palette, Colour); 3] {
        let (ink, ground) = (view.theme.ink, view.theme.ground);
        // They step back just as the copper under them does.
        let kept = self.ratsnest_by * (1.0 - self.back(view, front));
        let line = self.ratsnest.as_ref().map_or(0.0, |r| r.strength(view));
        let pulled = !view.ratsnest.pulled().is_empty();
        let lit = self.ratsnest_by * if pulled { 1.0 } else { self.lit_by };
        [
            (Palette::Route, weaker(ink, kept * line)),
            (Palette::LitRoute, weaker(ink, lit)),
            (Palette::LitRouteHalo, weaker(ground, lit)),
        ]
    }

    pub(super) fn draw_ratsnest(&self, pass: &mut wgpu::RenderPass) {
        let Some(ratsnest) = &self.ratsnest else { return };
        let (lines, count) = &ratsnest.all;
        pass.set_pipeline(&self.flat.pipelines.ink);
        pass.set_vertex_buffer(0, lines.slice(..));
        pass.draw(0..4, 0..*count);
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

/// The lines of the lit nets, and first what lies round all of them, so that none cuts through another.
fn lit_inks(lines: &[Connection], origin: Point, ratio: f32) -> Vec<Ink> {
    let mut out = Vec::with_capacity(2 * lines.len());
    inks(lines, origin, Palette::LitRouteHalo, LIT_HALO * ratio, &mut out);
    inks(lines, origin, Palette::LitRoute, LIT_WIDTH * ratio, &mut out);
    out
}

fn inks(lines: &[Connection], origin: Point, colour: Palette, width: f32, out: &mut Vec<Ink>) {
    for &(net, a, b) in lines {
        // Two things right above each other still have to be joined, which shows as a dot.
        let width = if a == b { width + DOT } else { width };
        line(a, b, origin, colour, width, 0.0, out);
        if let Some(ink) = out.last_mut() {
            ink.prim.bits |= net_bits(net);
        }
    }
}
