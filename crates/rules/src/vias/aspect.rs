//! How deep the hole of a via is for its width, and how deep it may be.

use ecad_model::{Nm, Via, ViaSpan};

use crate::{Reason, Rules};

/// The depth of a hole against its width, and the most the board allows for vias of its kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AspectRatio {
    pub depth: Nm,
    pub found: f64,
    /// `None` for no limit.
    pub most: Option<f64>,
    pub reason: Reason,
}

impl AspectRatio {
    /// Whether the hole is deeper for its width than allowed.
    pub fn is_too_deep(&self) -> bool {
        self.most.is_some_and(|most| self.found > most + f64::EPSILON * most)
    }
}

impl Rules {
    /// How deep the hole of a via is for its width, from the layer stack. `None` for a via without a hole.
    pub fn aspect_ratio(&self, via: &Via) -> Option<AspectRatio> {
        if via.drill <= 0 {
            return None;
        }
        let board = self.board();
        let depth = board.depth_of(ViaSpan::of(via));
        let most = board.via_rules.of(via.kind).aspect_ratio;
        Some(AspectRatio {
            depth,
            found: depth as f64 / via.drill as f64,
            most,
            reason: if most.is_some() { Reason::Board } else { Reason::Nothing },
        })
    }
}
