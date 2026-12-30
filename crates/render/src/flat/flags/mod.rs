//! Marks at every place where something is wrong, as large on screen whatever the zoom. There can be tens of
//! thousands, and they change only when the checks have run, so they stay on the graphics card.
//!
//! - `groups`: places that would lie over each other from afar, told as one

mod groups;

use std::{f32::consts::PI, sync::Arc};

use ecad_model::*;

use super::{
    Flat,
    marks::{line, strokes},
    palette::Palette,
    prims::Ink,
};
use crate::{
    camera::Camera,
    colour::{Colour, weaker},
    gpu::buffer,
    settle::Settle,
};
use groups::{Group, group, reach};

/// Pixels from the middle of a mark to its edge, the ground round it, and the line of a ring.
const RADIUS: f32 = 3.2;
const HALO: f32 = 1.4;
const RING: f32 = 1.7;

/// Marks that would cover more of the drawing than this grow fainter, or a drawing with thousands of them could not
/// be seen from afar. They never fade below the second.
const CROWDED: f32 = 0.07;
const FAINTEST: f32 = 0.4;

/// Pixels from the middle of a group to its edge, the ground round it, and the height of its number.
const GROUP: f32 = 11.0;
const GROUP_HALO: f32 = 2.5;
const NUMBER: f64 = 9.0;

/// Places where something is wrong. Errors are discs and warnings are rings, so that nobody has to tell the two apart
/// by colour.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub errors: Vec<Point>,
    pub warnings: Vec<Point>,
    /// Those that the things themselves show once they are large enough, each with whether it is an error.
    pub shown_by_things: Vec<(Point, bool)>,
}

impl Flags {
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty() && self.warnings.is_empty() && self.shown_by_things.is_empty()
    }

    /// All places, each with whether it is an error.
    fn all(&self) -> Vec<(Point, bool)> {
        let errors = self.errors.iter().map(|&at| (at, true));
        let warnings = self.warnings.iter().map(|&at| (at, false));
        errors
            .chain(warnings)
            .chain(self.shown_by_things.iter().copied())
            .collect()
    }
}

/// What the marks of a drawing are made for. A new drawing may lie where an old one was in memory, but only one with the
/// same origin can keep the marks.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Sight {
    /// Tells one scene from another.
    pub drawing: usize,
    pub origin: Point,
    pub ratio: f32,
    pub camera: Camera,
    /// Interface pixels to the millimetre from which on each place has a mark of its own.
    pub close: f64,
}

impl Sight {
    /// Nanometres in an interface pixel, when places are told together.
    fn pixel_from_afar(&self) -> Option<f64> {
        let pixel = f64::from(self.ratio) / self.camera.scale;
        (1e6 / pixel < self.close).then_some(pixel)
    }

    pub(crate) fn is_from_afar(&self) -> bool {
        self.pixel_from_afar().is_some()
    }

    /// Whether marks made for `other` look the same here. Only those from afar depend on the zoom.
    fn is_like(&self, other: &Self) -> bool {
        let zoom = |seen: &Self| seen.pixel_from_afar().map(|pixel| (pixel, seen.camera.flipped));
        self.is_of(other) && zoom(self) == zoom(other)
    }

    /// Whether it is the same drawing.
    fn is_of(&self, other: &Self) -> bool {
        (self.drawing, self.origin, self.ratio) == (other.drawing, other.origin, other.ratio)
    }
}

/// The marks of one drawing on the graphics card.
struct GpuFlags {
    from: Arc<Flags>,
    made_for: Sight,
    inks: wgpu::Buffer,
    count: u32,
    /// How many errors and warnings have a mark of their own.
    alone: [usize; 2],
}

/// The marks of a renderer, which come and go softly.
#[derive(Default)]
pub(crate) struct Flagged {
    gpu: Option<GpuFlags>,
    /// The groups from afar, and how far apart they were gathered.
    groups: Option<(Arc<Flags>, f64, Vec<Group>)>,
    /// How strongly they show.
    by: f32,
}

impl Flagged {
    pub(crate) fn settle(&mut self, settle: &mut Settle, flags: &Flags) {
        settle.show(&mut self.by, !flags.is_empty());
    }

    /// Copies the marks to the graphics card if they are new.
    pub(crate) fn write(&mut self, device: &wgpu::Device, flags: &Arc<Flags>, seen: Sight) {
        // Marks that fade away stay, but never over another drawing.
        if self.by == 0.0 || self.gpu.as_ref().is_some_and(|gpu| !gpu.made_for.is_of(&seen)) {
            (self.gpu, self.groups) = (None, None);
        }
        let is_there = |gpu: &GpuFlags| Arc::ptr_eq(&gpu.from, flags) && gpu.made_for.is_like(&seen);
        if flags.is_empty() || self.gpu.as_ref().is_some_and(is_there) {
            return;
        }
        let (alone, together) = match seen.pixel_from_afar() {
            Some(pixel) => apart(self.grouped(flags, reach(pixel))),
            None => (flags.clone(), vec![]),
        };
        let mut inks = inks(&alone, seen.origin, seen.ratio);
        for group in &together {
            numbered(group, &seen, &mut inks);
        }
        self.gpu = Some(GpuFlags {
            from: flags.clone(),
            made_for: seen,
            inks: buffer(device, &inks, wgpu::BufferUsages::VERTEX),
            count: inks.len() as u32,
            alone: [alone.errors.len(), alone.warnings.len()],
        });
    }

    fn grouped(&mut self, flags: &Arc<Flags>, reach: f64) -> &[Group] {
        let is_there = |(from, was, _): &(Arc<Flags>, f64, _)| Arc::ptr_eq(from, flags) && *was == reach;
        let old = self.groups.take().filter(is_there);
        let new = || (flags.clone(), reach, group(&flags.all(), reach));
        &self.groups.insert(old.unwrap_or_else(new)).2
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
        let alone = self.gpu.as_ref().map_or([0; 2], |gpu| gpu.alone);
        let [errors, warnings] = alone.map(|count| crowding(count, drawing, camera.scale as f32, ratio));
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

/// Places by themselves, and the groups of several.
fn apart(groups: &[Group]) -> (Arc<Flags>, Vec<Group>) {
    let (alone, together): (Vec<Group>, Vec<Group>) = groups.iter().partition(|group| group.count == 1);
    let places = |is_error| alone.iter().filter(move |g| g.has_error == is_error).map(|g| g.at);
    let alone = Flags {
        errors: places(true).collect(),
        warnings: places(false).collect(),
        shown_by_things: vec![],
    };
    (Arc::new(alone), together)
}

/// A disc with how many there are.
fn numbered(group: &Group, seen: &Sight, out: &mut Vec<Ink>) {
    let radius = GROUP + (group.count as f32 / 6.0).min(4.0);
    let (disc, halo) = match group.has_error {
        true => (Palette::Flag, Palette::FlagHalo),
        false => (Palette::WarningFlag, Palette::WarningFlagHalo),
    };
    let (at, ratio) = (group.at, seen.ratio);
    line(at, at, seen.origin, halo, 2.0 * (radius + GROUP_HALO) * ratio, 0.0, out);
    line(at, at, seen.origin, disc, 2.0 * radius * ratio, 0.0, out);
    let words = match group.count {
        count @ 0..1000 => count.to_string(),
        count => format!("{}k", count / 1000),
    };
    let (letters, width) = strokes(&words);
    let pixel = f64::from(ratio) / seen.camera.scale;
    let flip = if seen.camera.flipped { -1.0 } else { 1.0 };
    let place = |[x, y]: [f64; 2]| {
        let by = [(x - width / 2.0) * flip, y + 0.5].map(|v| (v * NUMBER * pixel).round() as Nm);
        at + Point::new(by[0], by[1])
    };
    for [a, b] in letters {
        line(place(a), place(b), seen.origin, halo, 1.7 * ratio, 0.0, out);
    }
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
            ..Flags::default()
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
