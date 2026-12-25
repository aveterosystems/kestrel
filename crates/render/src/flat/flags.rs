//! Marks at every place where something is wrong, as large on screen whatever the zoom. There can be tens of
//! thousands, and they change only when the checks have run, so they stay on the graphics card.

use std::{f32::consts::PI, sync::Arc};

use ecad_model::*;

use super::{Flat, marks::line, palette::Palette, prims::Ink};
use crate::{
    camera::Camera,
    colour::{Colour, weaker},
    gpu::buffer,
    settle::Settle,
};

/// Pixels from the middle of a mark to its edge, the ground round it, and the line of a ring.
const RADIUS: f32 = 3.2;
const HALO: f32 = 1.4;
const RING: f32 = 1.7;

/// Marks that would cover more of the drawing than this grow fainter, or a drawing with thousands of them could not
/// be seen from afar. They never fade below the second.
const CROWDED: f32 = 0.07;
const FAINTEST: f32 = 0.4;

/// Places where something is wrong. Errors are discs and warnings are rings, so that nobody has to tell the two apart
/// by colour.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub errors: Vec<Point>,
    pub warnings: Vec<Point>,
}

impl Flags {
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty() && self.warnings.is_empty()
    }
}

/// The marks of one drawing on the graphics card.
struct GpuFlags {
    from: Arc<Flags>,
    /// The drawing, its origin and the pixel ratio they were made for. A new drawing may lie where an old one was in
    /// memory, but only one with the same origin can keep the marks.
    made_for: (usize, Point, f32),
    inks: wgpu::Buffer,
    count: u32,
}

/// The marks of a renderer, which come and go softly.
#[derive(Default)]
pub(crate) struct Flagged {
    gpu: Option<GpuFlags>,
    /// How strongly they show.
    by: f32,
}

impl Flagged {
    pub(crate) fn settle(&mut self, settle: &mut Settle, flags: &Flags) {
        settle.show(&mut self.by, !flags.is_empty());
    }

    /// Copies the marks to the graphics card if they are new. `drawing` tells one scene from another.
    pub(crate) fn write(
        &mut self,
        device: &wgpu::Device,
        flags: &Arc<Flags>,
        drawing: usize,
        origin: Point,
        ratio: f32,
    ) {
        let made_for = (drawing, origin, ratio);
        // Marks that fade away stay, but never over another drawing.
        if self.by == 0.0 || self.gpu.as_ref().is_some_and(|gpu| gpu.made_for != made_for) {
            self.gpu = None;
        }
        if flags.is_empty() || self.gpu.as_ref().is_some_and(|gpu| Arc::ptr_eq(&gpu.from, flags)) {
            return;
        }
        let inks = inks(flags, origin, ratio);
        self.gpu = Some(GpuFlags {
            from: flags.clone(),
            made_for,
            inks: buffer(device, &inks, wgpu::BufferUsages::VERTEX),
            count: inks.len() as u32,
        });
    }

    /// The colours of the marks: what lies round them, errors and warnings. `kept` is how much is
    /// left of them beside what is picked out.
    pub(crate) fn colours(
        &self,
        [ground, error, warning]: [Colour; 3],
        drawing: &Rect,
        camera: &Camera,
        ratio: f32,
        kept: f32,
    ) -> [(Palette, Colour); 4] {
        let kept = self.by * kept;
        let strength = |places: fn(&Flags) -> usize| {
            let count = self.gpu.as_ref().map_or(0, |gpu| places(&gpu.from));
            crowding(count, drawing, camera.scale as f32, ratio)
        };
        let (errors, warnings) = (strength(|f| f.errors.len()), strength(|f| f.warnings.len()));
        // What lies round them goes first, as it covers most.
        let halo = |strength: f32| (strength * 2.0 - 1.0).max(0.0);
        [
            (Palette::Flag, weaker(error, kept * errors)),
            (Palette::FlagHalo, weaker(ground, kept * halo(errors))),
            (Palette::WarningFlag, weaker(warning, kept * warnings)),
            (Palette::WarningFlagHalo, weaker(ground, kept * halo(warnings))),
        ]
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass, flat: &Flat) {
        let Some(gpu) = &self.gpu else { return };
        pass.set_pipeline(&flat.pipelines.ink);
        pass.set_vertex_buffer(0, gpu.inks.slice(..));
        pass.draw(0..4, 0..gpu.count);
    }
}

/// How strongly marks show that share a drawing with this many others.
fn crowding(count: usize, drawing: &Rect, scale: f32, ratio: f32) -> f32 {
    // An empty drawing has its corners reversed, and their difference would overflow.
    if drawing.is_empty() {
        return 1.0;
    }
    let size = drawing.max - drawing.min;
    let area = size.x as f32 * scale * size.y as f32 * scale;
    let covered = count as f32 * PI * (RADIUS * ratio).powi(2) / area.max(1.0);
    (CROWDED / covered.max(CROWDED)).max(FAINTEST)
}

/// Warnings first, so that errors lie over them.
fn inks(flags: &Flags, origin: Point, ratio: f32) -> Vec<Ink> {
    let mut out = Vec::with_capacity(2 * (flags.errors.len() + flags.warnings.len()));
    let mut discs = |places: &[Point], colour, radius: f32, ring: f32| {
        for &at in places {
            line(at, at, origin, colour, 2.0 * radius * ratio, 0.0, &mut out);
            if let Some(last) = out.last_mut() {
                last.line = ring * ratio;
            }
        }
    };
    let ring = RADIUS - RING / 2.0;
    discs(&flags.warnings, Palette::WarningFlagHalo, ring, RING + 2.0 * HALO);
    discs(&flags.warnings, Palette::WarningFlag, ring, RING);
    discs(&flags.errors, Palette::FlagHalo, RADIUS + HALO, 0.0);
    discs(&flags.errors, Palette::Flag, RADIUS, 0.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_of_marks_grow_faint_from_afar_and_strong_close_up() {
        let board = Rect::around([Point::ZERO, Point::mm(100.0, 80.0)]);
        // Eight pixels to the millimetre fit such a board into a window.
        let far = 8e-6;
        assert_eq!(crowding(10, &board, far, 1.0), 1.0);
        assert_eq!(crowding(20_000, &board, far, 1.0), FAINTEST);
        assert_eq!(crowding(20_000, &board, far * 20.0, 1.0), 1.0);
    }

    #[test]
    fn marks_over_an_empty_drawing_show_at_full_strength() {
        assert_eq!(crowding(5, &Rect::EMPTY, 8e-6, 1.0), 1.0);
    }

    #[test]
    fn errors_lie_over_warnings_and_are_filled() {
        let flags = Flags {
            errors: vec![Point::mm(1.0, 1.0)],
            warnings: vec![Point::mm(2.0, 2.0)],
        };
        let inks = inks(&flags, Point::ZERO, 2.0);
        let drawn: Vec<_> = inks.iter().map(|ink| (ink.colour, ink.line > 0.0)).collect();
        assert_eq!(
            drawn,
            [
                (Palette::WarningFlagHalo as u32, true),
                (Palette::WarningFlag as u32, true),
                (Palette::FlagHalo as u32, false),
                (Palette::Flag as u32, false),
            ]
        );
    }
}
