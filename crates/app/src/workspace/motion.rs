//! Sliding everything to its place in a new layout.

use std::time::Instant;

use gpui::{Context, Window};
use gpui_base::motion::Easing;

use crate::{
    layout::{Frame, Panel, Rect},
    widgets::progress,
    workspace::Workspace,
};

/// Everything on its way from where it was to where the layout wants it.
#[derive(Default)]
pub(crate) struct Sliding {
    pub drawn: DrawnPlaces,
    pub(super) moving: Option<Moving>,
    /// How long the next change of layout takes, in milliseconds, and how it speeds up and slows down.
    pub next: Option<(u64, Easing)>,
}

/// Everything that slides when the layout changes, where it was last drawn.
#[derive(Clone, Default)]
pub(crate) struct DrawnPlaces {
    pub panels: Vec<(Panel, Vec<Panel>, Rect)>,
    pub bar: Rect,
    pub panes: [Rect; 2],
    pub feet: [Rect; 2],
}

/// A slide to a new layout.
pub(crate) struct Moving {
    pub(super) from: DrawnPlaces,
    pub(super) at: Instant,
    pub(super) time: u64,
    pub(super) ease: Easing,
}

/// Where everything is drawn in this frame.
pub(crate) struct Step {
    pub(super) now: DrawnPlaces,
    /// Panels that were in the old layout only, and those in the new one only, which fade by `fade`.
    pub(super) leaving: Vec<(Panel, Vec<Panel>, Rect)>,
    pub(super) fresh: Vec<Panel>,
    pub(super) fade: f32,
}

impl Sliding {
    /// Starts a move if one was asked for, and says how far everything has come.
    pub(crate) fn step(&mut self, frame: &Frame, window: &mut Window, cx: &mut Context<Workspace>) -> Step {
        if let Some((time, ease)) = self.next.take()
            && !cx.reduce_motion()
            && self.drawn.bar.w > 0.
        {
            self.moving = Some(Moving {
                from: self.drawn.clone(),
                at: Instant::now(),
                time,
                ease,
            });
        }
        let mut step = Step {
            now: DrawnPlaces {
                panels: frame.panels.clone(),
                bar: frame.bar,
                panes: frame.panes,
                feet: frame.feet,
            },
            leaving: vec![],
            fresh: vec![],
            fade: 1.,
        };
        if let Some(m) = &self.moving {
            let p = progress(m.at, m.time, window, cx);
            if p >= 1. {
                self.moving = None;
            } else {
                step.blend(m, p, frame);
            }
        }
        self.drawn = step.now.clone();
        step
    }
}

impl Step {
    /// Puts everything part of the way between its old place and its new one.
    fn blend(&mut self, moving: &Moving, p: f32, frame: &Frame) {
        let k = moving.ease.sample(p);
        self.fade = Easing::EaseOut.sample((p * moving.time as f32 / 200.).min(1.));
        for (panel, _, r) in &mut self.now.panels {
            match moving.from.panels.iter().find(|f| f.0 == *panel) {
                Some(f) => *r = f.2.mix(r, k),
                None => self.fresh.push(*panel),
            }
        }
        if self.fade < 1. {
            let gone = moving.from.panels.iter().filter(|f| frame.panel(f.0).is_none());
            self.leaving.extend(gone.cloned());
        }
        self.now.bar = moving.from.bar.mix(&self.now.bar, k);
        for (r, f) in self.now.panes.iter_mut().zip(&moving.from.panes) {
            *r = f.mix(r, k);
        }
        for (r, f) in self.now.feet.iter_mut().zip(&moving.from.feet) {
            *r = f.mix(r, k);
        }
    }

    /// How solid a panel is drawn.
    pub(crate) fn opacity(&self, panel: Panel, leaving: bool) -> f32 {
        if leaving {
            1. - self.fade
        } else if self.fresh.contains(&panel) {
            self.fade
        } else {
            1.
        }
    }
}
