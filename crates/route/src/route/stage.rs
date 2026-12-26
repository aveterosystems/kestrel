//! Fixing the head with a click, and taking it back.

use ecad_model::{LayerId, TrackShape, Via};

use super::head::{self, Head};
use super::spot::Spot;
use super::trail::Trail;
use super::{Next, Route};
use crate::clash::ClashKind;
use crate::push::Pushed;
use crate::shape::{Corners, Path};
use crate::tool::Pen;

/// What a click has fixed.
#[derive(Clone)]
pub(super) struct Stage {
    pub path: Path,
    pub shapes: Vec<TrackShape>,
    pub corners: Corners,
    pub pen: Pen,
    pub via: Option<Via>,
    /// What it ends on.
    pub on: Option<Spot>,
    /// The layer of the next stage.
    pub leads_to: LayerId,
    /// What this and the clicks before have pushed aside.
    pub pushed: Pushed,
    /// Whether it is a neck-down at a pad.
    pub is_neck: bool,
    /// Whether the click that fixed it has fixed the next one too.
    pub goes_with_next: bool,
}

/// What came of a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixed {
    /// There was nothing to fix, or it would leave the board.
    Nothing,
    /// The route goes on from there.
    GoesOn,
    /// It has arrived on something of its net. Now it can be laid.
    Arrived,
}

impl Route {
    /// Fixes the head as it was last shown.
    pub fn fix(&mut self) -> Fixed {
        if self.is_done {
            return Fixed::Arrived;
        }
        if self.head.clashes.iter().any(|clash| clash.kind == ClashKind::Outside) {
            return Fixed::Nothing;
        }
        let head = std::mem::take(&mut self.head);
        let changes = self
            .next
            .filter(|_| head.has_via || head.on.is_some_and(|spot| self.goes_on_from(&spot)));
        if head.path.is_empty() && head.entry.is_empty() && changes.is_none() {
            return Fixed::Nothing;
        }
        self.push(head, changes);
        if changes.is_none() && self.stages.last().is_some_and(|stage| stage.on.is_some()) {
            self.is_done = true;
            return Fixed::Arrived;
        }
        self.start_trail();
        Fixed::GoesOn
    }

    fn push(&mut self, head: Head, changes: Option<Next>) {
        let at = head.path.end().unwrap_or(self.start_of_head());
        let via = self.drill().filter(|_| head.has_via);
        let leads_to = changes.map_or(self.pen.layer, |next| next.layer);
        let pushed = head.pushed.unwrap_or_else(|| self.pushed_before());
        let exit = self.neck_stage(head.exit, None, &pushed);
        let entry = self.neck_stage(head.entry, head.on, &pushed);
        self.stages.extend(exit);
        self.stages.push(Stage {
            path: head.path,
            shapes: head.shapes,
            corners: self.options.corners,
            pen: self.pen,
            via: via.map(|drill| drill.via(at)),
            on: head.on.filter(|_| entry.is_none()),
            leads_to,
            pushed,
            is_neck: false,
            goes_with_next: entry.is_some(),
        });
        self.stages.extend(entry);
        if changes.is_some() {
            (self.next, self.via_room) = (None, None);
            self.go_on_layer(leads_to);
        }
    }

    pub(super) fn start_trail(&mut self) {
        self.trail = Trail::new(self.start_of_head(), self.pen.width, self.heading());
    }

    /// Takes the last click back. `false` when there is none.
    pub fn take_back(&mut self) -> bool {
        let Some(mut stage) = self.stages.pop() else {
            return false;
        };
        while self.stages.last().is_some_and(|before| before.goes_with_next)
            && let Some(before) = self.stages.pop()
        {
            // The full width goes on, not that of a neck-down.
            stage = if before.is_neck { stage } else { before };
        }
        self.is_done = false;
        (self.next, self.via_room) = (None, None);
        self.arrived = Path::default();
        if stage.pen != self.pen {
            self.take_up(stage.pen);
        }
        self.start_trail();
        self.head = self.head_to(self.pointer, head::WORK);
        true
    }
}
