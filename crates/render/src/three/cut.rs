//! Where a cut goes through the scene, and what it leaves standing.

use ecad_model::*;
use glam::DVec3;

use crate::{
    board,
    three::view::{Axis, View},
};

/// A cut as the scene has it, in millimetres from its origin.
#[derive(Clone, Copy)]
pub struct Saw {
    pub axis: Axis,
    pub at: f64,
    /// The way to what is taken away, as a sign along the axis.
    pub side: f64,
}

impl Saw {
    /// The cut of a view, if it has one.
    pub fn new(scene: &board::Scene, view: &View) -> Option<Self> {
        let ((axis, side), cut) = view.cut_side().zip(view.cut)?;
        let from = match axis {
            Axis::X => scene.origin.x,
            Axis::Y => scene.origin.y,
        };
        Some(Self {
            axis,
            at: (cut.at - from) as f64 / MM as f64,
            side,
        })
    }

    /// Which coordinate it is at.
    pub fn across(&self) -> usize {
        (self.axis == Axis::Y) as usize
    }

    /// How far a place is into what is taken away. Below zero it stays.
    pub fn beyond(&self, p: DVec3) -> f64 {
        self.side * (p[self.across()] - self.at)
    }
}
