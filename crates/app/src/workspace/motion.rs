//! Sliding everything to its place in a new layout.

use std::time::Instant;

use gpui_base::motion::Easing;

use crate::layout::{Panel, Rect};

/// Everything that slides when the layout changes, where it was last drawn.
#[derive(Clone, Default)]
pub struct Shown {
    pub panels: Vec<(Panel, Vec<Panel>, Rect)>,
    pub bar: Rect,
    pub panes: [Rect; 2],
}

pub(super) struct Moving {
    pub(super) from: Shown,
    pub(super) at: Instant,
    pub(super) time: u64,
    pub(super) ease: Easing,
}
