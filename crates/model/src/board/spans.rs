//! The layers that vias may run between.

use crate::{Board, LayerId, Nm, StackKind, Via, ViaKind};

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

    /// How deep the hole of a span is. A drill goes through the copper at both ends, a laser stops on the last. Without
    /// a stack the copper layers are taken to be evenly apart.
    pub fn depth_of(&self, span: ViaSpan) -> Nm {
        let (upper, lower) = (span.layers.0.min(span.layers.1), span.layers.0.max(span.layers.1));
        let at = |layer| {
            self.stackup
                .iter()
                .position(|sheet| sheet.kind == StackKind::Copper(layer))
        };
        let (Some(first), Some(last)) = (at(upper), at(lower)) else {
            return self.even_depth(upper, lower);
        };
        let is_from_below = self.copper().last() == Some(lower);
        let sheets = match (span.is_micro && first < last, is_from_below) {
            (false, _) => first..last + 1,
            (true, false) => first..last,
            (true, true) => first + 1..last + 1,
        };
        self.stackup[sheets].iter().map(|sheet| sheet.thickness).sum()
    }

    fn even_depth(&self, upper: LayerId, lower: LayerId) -> Nm {
        let place = |layer| self.copper().position(|l| l == layer).unwrap_or(0) as Nm;
        let gaps = (self.copper().count() as Nm - 1).max(1);
        self.thickness * (place(lower) - place(upper)) / gaps
    }

    /// Whether the stack has the span of a via. Without a list of spans it has them all.
    pub fn has_span_for(&self, via: &Via) -> bool {
        self.spans.is_empty() || self.spans.contains(&ViaSpan::of(via))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{CopperUse, Layer, LayerKind, Side, StackLayer};

    /// Four copper layers of 35 µm, with 100 µm prepreg outside and a 1 mm core inside.
    fn board(with_stack: bool) -> Board {
        let copper = |n: u8| Layer {
            name: format!("L{n}").into(),
            title: None,
            kind: LayerKind::Copper(CopperUse::Signal),
            side: Side::Inner,
        };
        let sheet = |kind, thickness| StackLayer {
            name: "".into(),
            kind,
            thickness,
            material: None,
            colour: None,
            permittivity: None,
            loss_tangent: None,
            roughness: Default::default(),
            spec_frequency: None,
            dielectric_model: Default::default(),
        };
        let cu = |n| sheet(StackKind::Copper(LayerId(n)), 35_000);
        let stack = vec![
            sheet(StackKind::Finish, 10_000),
            cu(0),
            sheet(StackKind::Prepreg, 100_000),
            cu(1),
            sheet(StackKind::Core, 1_000_000),
            cu(2),
            sheet(StackKind::Prepreg, 100_000),
            cu(3),
            sheet(StackKind::Finish, 10_000),
        ];
        Board {
            thickness: 1_340_000,
            layers: Arc::new((0..4).map(copper).collect()),
            stackup: Arc::new(if with_stack { stack } else { vec![] }),
            ..Board::default()
        }
    }

    fn span(upper: u8, lower: u8, is_micro: bool) -> ViaSpan {
        ViaSpan {
            layers: (LayerId(upper), LayerId(lower)),
            is_micro,
        }
    }

    #[test]
    fn a_drill_goes_through_both_ends_and_a_laser_stops_on_the_last() {
        let board = board(true);
        assert_eq!(board.depth_of(span(0, 3, false)), 1_340_000);
        assert_eq!(board.depth_of(span(0, 1, false)), 170_000);
        assert_eq!(board.depth_of(span(0, 1, true)), 135_000);
        // From below it starts on the bottom copper.
        assert_eq!(board.depth_of(span(2, 3, true)), 135_000);
        assert_eq!(board.depth_of(span(1, 2, false)), 1_070_000);
    }

    #[test]
    fn without_a_stack_layers_are_evenly_apart() {
        let board = board(false);
        assert_eq!(board.depth_of(span(0, 3, false)), 1_340_000);
        assert_eq!(board.depth_of(span(0, 1, true)), 1_340_000 / 3);
    }
}
