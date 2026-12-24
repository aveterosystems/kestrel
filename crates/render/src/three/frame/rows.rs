//! What lies along the cut, one row for each height.

use ecad_model::*;

use super::{
    Frame, Globals,
    plan::{Cover, Job, Slot, holes, kinds},
};
use crate::{
    board::{LayerMode, Light},
    flat::seen::Seen,
    three::{cut::Saw, scene::Hole, stack::PLATING, view::Axis},
};

/// What is drawn into the rows of the cut face.
pub struct Rows {
    pub globals: Globals,
    pub jobs: Vec<Job>,
    pub count: u32,
    pub seen: Seen,
    /// Those the cut goes through or nearly so.
    pub holes: Vec<Hole>,
    /// Pixels in a row.
    pub along: u32,
}

/// Rows are a tenth of a micrometre deep.
const DEEP: f64 = 1e-4;

impl Frame<'_> {
    /// Everything along the cut: for each copper layer a row, for each gap below one a row, and one for the board.
    pub fn rows(&self, along: u32, light: Option<&Light>) -> Option<Rows> {
        let saw = self.saw.filter(|_| self.view.mode != LayerMode::Only)?;
        let [from, to] = self.stretch(&saw);
        let nm = |v: f64| (v * MM as f64) as i64;
        let (mut min, mut max) = ([nm(saw.at) - 10; 2], [nm(saw.at) + 10; 2]);
        let k = 1 - saw.across();
        (min[k], max[k]) = (nm(from) - 1000, nm(to) + 1000);
        Some(Rows {
            globals: self.row_globals(&saw, [from, to], along),
            jobs: self.row_jobs(light),
            count: 2 * self.coppers() as u32 + 1,
            seen: Seen { min, max, small: 0.0 },
            holes: self.cut_holes(&saw),
            along,
        })
    }

    /// The part of the cut that is worth drawing. Only what is in view, so that a close look gets sharp rows.
    fn stretch(&self, saw: &Saw) -> [f64; 2] {
        let o = self.scene.flat.origin;
        let r = self.scene.flat.outline;
        let span = match saw.axis {
            Axis::X => [r.min.y - o.y, r.max.y - o.y],
            Axis::Y => [r.min.x - o.x, r.max.x - o.x],
        };
        let [from, to] = [to_mm(span[0]) - 0.1, to_mm(span[1]) + 0.1];
        let seen = self.sight.along(saw).map(|[a, b]| [from.max(a), to.min(b)]);
        seen.filter(|[a, b]| a < b).unwrap_or([from, to])
    }

    /// A camera of its own, which looks straight down on a strip along the cut.
    fn row_globals(&self, saw: &Saw, [from, to]: [f64; 2], along: u32) -> Globals {
        let k = 1 - saw.across();
        let long = (to - from).max(1e-3);
        let mut centre = [saw.at; 2];
        centre[k] = (from + to) / 2.0;
        let nanos = centre.map(|v| (v * MM as f64).round());
        let mut field = self.globals.field;
        for i in 0..2 {
            field[i] += (nanos[i] / MM as f64 - self.sight.centre[i]) as f32 * field[i + 2];
        }
        let (mut x, mut y) = ([0.0; 4], [0.0; 4]);
        x[k] = (2.0 / long) as f32;
        y[1 - k] = (2.0 / DEEP) as f32;
        let start = nanos[k] / MM as f64 - long / 2.0;
        Globals {
            x,
            y,
            z: [0.0; 4],
            w: [0.0, 0.0, 0.0, 1.0],
            centre: nanos.map(|v| v as i32),
            part: [0.0; 2],
            half: [along as f32 / 2.0, 0.5],
            field,
            rows: [start as f32, long as f32, 0.0, 0.0],
            ..self.globals
        }
    }

    /// In a row of copper the channels are copper, barrels, holes and what is lit. Gaps have the same but no copper,
    /// and the last row has the board and the mask on both sides.
    fn row_jobs(&self, light: Option<&Light>) -> Vec<Job> {
        let stack = &self.scene.stack;
        let n = self.coppers();
        let mut jobs: Vec<Job> = vec![];
        let mut job = |row: usize, channel: usize, mut slot: Slot, what: Vec<Cover>| {
            slot.paint[channel] = 1.0;
            slot.from = [0.0, row as f32];
            slot.z = 0.0;
            jobs.push((row, slot, what));
        };
        let bore = |copper: u32, grow: f64| Slot {
            kinds: holes(1.0, 1.0),
            copper,
            grow: grow as f32,
            ..Default::default()
        };
        for (i, &layer) in stack.copper.iter().enumerate().take(n) {
            if self.view.visible.contains(layer) {
                let (slot, what) = self.copper(i, 0.0, 1.0);
                job(i, 0, slot, what);
                if let Some((slot, what)) = light.and_then(|l| self.lit(l, i, 0.0, 1.0)) {
                    job(i, 3, slot, what);
                }
            }
            job(i, 1, bore(1 << i, PLATING), vec![Cover::Holes]);
            job(i, 2, bore(1 << i, 0.0), vec![Cover::Holes]);
            if i + 1 < n {
                job(n + i, 1, bore(3 << i, PLATING), vec![Cover::Holes]);
                job(n + i, 2, bore(3 << i, 0.0), vec![Cover::Holes]);
                if light.is_some() {
                    job(n + i, 3, bore(3 << i, PLATING), vec![Cover::LitHoles]);
                }
            }
        }
        job(2 * n, 0, Slot::default(), vec![Cover::Face]);
        for (channel, side) in [(1, Side::Top), (2, Side::Bottom)] {
            if let Some(l) = self.layer(LayerKind::Mask, side) {
                let slot = Slot {
                    kinds: kinds(1.0),
                    ..Default::default()
                };
                job(2 * n, channel, slot, vec![Cover::Layer(l)]);
            }
        }
        jobs
    }

    fn cut_holes(&self, saw: &Saw) -> Vec<Hole> {
        let near = |h: &&Hole| {
            let [a, b] = [h.a, h.b].map(|p| p[saw.across()] as f64);
            let r = (h.r + h.plating) as f64 + 1000.0;
            (a.min(b) - r..=a.max(b) + r).contains(&(saw.at * MM as f64))
        };
        self.scene.holes.iter().filter(near).copied().collect()
    }
}
