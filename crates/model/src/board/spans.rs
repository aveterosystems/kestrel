//! The layers that vias may run between.

use crate::{Board, LayerId, Via, ViaKind};

/// Two copper layers that vias may run between, which is what the maker has to drill and press the board for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViaSpan {
    /// The upper one first.
    pub layers: (LayerId, LayerId),
    /// Made with a laser rather than a drill.
    pub is_micro: bool,
}

impl ViaSpan {
    /// The span of a via.
    pub fn of(via: &Via) -> Self {
        Self {
            layers: via.span,
            is_micro: via.kind == ViaKind::Micro,
        }
    }

    /// Whether a via of this span joins two layers.
    pub fn joins(&self, a: LayerId, b: LayerId) -> bool {
        self.layers.0 <= a.min(b) && self.layers.1 >= a.max(b)
    }
}

impl Board {
    /// The span of a plain via, from the top to the bottom. `None` without copper.
    pub fn through_span(&self) -> Option<ViaSpan> {
        Some(ViaSpan {
            layers: (self.copper().next()?, self.copper().last()?),
            is_micro: false,
        })
    }

    /// What a via of this span is.
    pub fn kind_of_span(&self, span: ViaSpan) -> ViaKind {
        let outer = self.through_span().map(|through| through.layers);
        let is_outer = outer.map(|(top, bottom)| (span.layers.0 == top, span.layers.1 == bottom));
        match is_outer {
            _ if span.is_micro => ViaKind::Micro,
            Some((true, true)) => ViaKind::Through,
            Some((false, false)) => ViaKind::Buried,
            _ => ViaKind::Blind,
        }
    }

    /// Whether the stack has the span of a via. Without a list of spans it has them all.
    pub fn has_span_for(&self, via: &Via) -> bool {
        self.spans.is_empty() || self.spans.contains(&ViaSpan::of(via))
    }
}
