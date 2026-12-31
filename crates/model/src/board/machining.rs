//! What is drilled and cut out of plated holes again.
//!
//! How far it reaches is ported from `PADSTACK::MachiningKnockout` in KiCad's `pcbnew/padstack.cpp` and
//! `BOARD_STACKUP::GetLayerDistance` in `pcbnew/board_stackup_manager/board_stackup.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use crate::{Board, LayerId, Nm, StackKind, StackLayer};

/// What is taken out of a plated hole once it is made, so that less of it is left. Most holes have none of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Machining {
    /// Wider holes that drill its wall and rings out again.
    pub back_drills: [Option<BackDrill>; 2],
    /// What is cut into its mouth at the top and at the bottom.
    pub recesses: [Option<Recess>; 2],
}

/// A hole over another one, to leave no stub beyond the last layer that needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackDrill {
    pub width: Nm,
    /// The copper layers it takes, from the outside of the board inwards.
    pub span: (LayerId, LayerId),
}

/// A wide mouth for the head of a screw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recess {
    /// How wide it is at the face of the board.
    pub width: Nm,
    /// How deep it is. A cone without a depth, which is 0, ends where it is a point.
    pub depth: Nm,
    /// How wide the cone is, in degrees. `None` for one with straight sides.
    pub cone: Option<f64>,
}

impl Machining {
    /// The same on a board that is turned over. `opposite` gives the layer opposite another one.
    pub fn turned_over(&self, opposite: impl Fn(LayerId) -> LayerId) -> Self {
        let turned = |drill: BackDrill| BackDrill {
            span: (opposite(drill.span.0), opposite(drill.span.1)),
            ..drill
        };
        let [top, bottom] = self.recesses;
        let [down, up] = self.back_drills.map(|drill| drill.map(turned));
        Self {
            back_drills: [up, down],
            recesses: [bottom, top],
        }
    }

    /// The width of the widest thing taken out.
    pub fn widest(&self) -> Nm {
        let drills = self.back_drills.iter().flatten().map(|drill| drill.width);
        let recesses = self.recesses.iter().flatten().map(|recess| recess.width);
        drills.chain(recesses).max().unwrap_or(0)
    }
}

impl Recess {
    /// How wide it is this far below the face of the board.
    fn width_at(&self, distance: Nm) -> Option<Nm> {
        let slope = self
            .cone
            .filter(|angle| *angle > 0.0)
            .map(|angle| (angle / 2.0).to_radians().tan());
        let depth = match slope {
            Some(slope) if self.depth <= 0 => (self.width as f64 / 2.0 / slope) as Nm,
            _ => self.depth,
        };
        let width = self.width - (2.0 * distance as f64 * slope.unwrap_or(0.0)) as Nm;
        (distance < depth && width > 0).then_some(width)
    }
}

impl Board {
    /// How wide the hole is that machining makes of a via or pad on a copper layer. `None` where its wall and
    /// ring are left as they were.
    pub fn milled(&self, machining: Option<&Machining>, layer: LayerId) -> Option<Nm> {
        let machining = machining?;
        let last = self.copper().last().filter(|last| layer <= *last)?;
        let drills = machining.back_drills.iter().flatten();
        let drilled = drills.filter(|drill| {
            let (a, b) = drill.span;
            (a.min(b)..=a.max(b)).contains(&layer)
        });
        let faces = [LayerId(0), last].into_iter().zip(&machining.recesses);
        let recess = faces.filter_map(|(face, recess)| recess.as_ref()?.width_at(self.between(face, layer)));
        drilled
            .map(|drill| drill.width)
            .chain(recess)
            .filter(|width| *width > 0)
            .max()
    }

    /// Why the back drills of a hole that joins `span` and is `drill` wide do not fit it or the stack. `None` when
    /// they do. The first is made from the top and the second from the bottom, as KiCad has them.
    pub fn back_drill_fault(&self, machining: &Machining, span: (LayerId, LayerId), drill: Nm) -> Option<&'static str> {
        let copper: Vec<LayerId> = self.copper().collect();
        let outer = [*copper.first()?, *copper.last()?];
        let (top, bottom) = (span.0.min(span.1), span.0.max(span.1));
        for (side, back) in machining.back_drills.iter().enumerate() {
            let Some(back) = back else { continue };
            let end = back.span.1;
            let fault = match () {
                _ if back.span.0 != outer[side] => "The back drill must start at the outer layer.",
                _ if !copper.contains(&end) => "The back drill must end at a copper layer.",
                _ if !(top..=bottom).contains(&outer[side]) => {
                    "The hole doesn't reach the side the back drill starts from."
                }
                _ if !(top..=bottom).contains(&end) => "The back drill goes past the end of the hole.",
                _ if (side == 0 && end >= bottom) || (side == 1 && end <= top) => {
                    "The back drill removes the whole barrel."
                }
                _ if back.width <= drill => "The back drill must be wider than the hole.",
                _ => continue,
            };
            return Some(fault);
        }
        match machining.back_drills {
            [Some(down), Some(up)] if down.span.1 >= up.span.1 => Some("The two back drills overlap."),
            _ => None,
        }
    }

    /// The most barrel a back drill can leave: what lies between the last layer it takes and the next copper.
    pub fn stub_left(&self, back: &BackDrill) -> Option<Nm> {
        let (outer, end) = back.span;
        let next = if end >= outer {
            LayerId(end.0 + 1)
        } else {
            LayerId(end.0.checked_sub(1)?)
        };
        self.copper().find(|&l| l == next)?;
        let place = |wanted| self.stackup.iter().position(|s| s.kind == StackKind::Copper(wanted));
        let (Some(a), Some(b)) = (place(end), place(next)) else {
            let gaps = self.copper().count().max(2) as Nm - 1;
            return Some(self.thickness / gaps);
        };
        let between = &self.stackup[a.min(b) + 1..a.max(b)];
        Some(between.iter().map(|s| s.thickness).sum())
    }

    /// How far a copper layer is below one of the outer ones: from its outside to the middle of an inner one.
    fn between(&self, outer: LayerId, layer: LayerId) -> Nm {
        if outer == layer {
            return 0;
        }
        let place = |wanted| self.stackup.iter().position(|s| s.kind == StackKind::Copper(wanted));
        let (Some(from), Some(to)) = (place(outer), place(layer)) else {
            // Without a stack-up the layers are taken to be as far from each other as they can be.
            let gaps = self.copper().count().max(2) as Nm - 1;
            return self.thickness * (outer.0.abs_diff(layer.0) as Nm) / gaps;
        };
        // Of an inner layer half counts, so that this is where its middle is.
        let is_inner = layer != LayerId(0) && Some(layer) != self.copper().last();
        let half = |s: &StackLayer| is_inner && s.kind == StackKind::Copper(layer);
        let between = self.stackup[from.min(to)..=from.max(to)].iter();
        let counted = between.filter(|s| s.kind != StackKind::Finish);
        counted
            .map(|s| if half(s) { s.thickness / 2 } else { s.thickness })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{CopperUse, Layer, LayerKind, MM, Side};

    /// Four layers of copper 0.1 mm thick, with 0.4 mm between them.
    fn board() -> Board {
        let layer = |name: &str| Layer {
            name: name.into(),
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
        let copper = |n| sheet(StackKind::Copper(LayerId(n)), MM / 10);
        let glass = || sheet(StackKind::Core, 4 * MM / 10);
        Board {
            layers: Arc::new(["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"].map(layer).into()),
            stackup: Arc::new(vec![
                copper(0),
                glass(),
                copper(1),
                glass(),
                copper(2),
                glass(),
                copper(3),
            ]),
            ..Board::default()
        }
    }

    fn milled(machining: Machining) -> [Option<Nm>; 4] {
        let board = board();
        [0, 1, 2, 3].map(|l| board.milled(Some(&machining), LayerId(l)))
    }

    #[test]
    fn a_back_drill_takes_the_layers_it_goes_through() {
        let drill = BackDrill {
            width: 500,
            span: (LayerId(3), LayerId(2)),
        };
        let machining = Machining {
            back_drills: [None, Some(drill)],
            ..Machining::default()
        };
        assert_eq!(milled(machining), [None, None, Some(500), Some(500)]);
        let turned = machining.turned_over(|l| LayerId(3 - l.0));
        assert_eq!(milled(turned), [Some(500), Some(500), None, None]);
    }

    #[test]
    fn a_hole_turned_over_has_its_top_drill_at_the_bottom() {
        let drill = BackDrill {
            width: MM,
            span: (LayerId(0), LayerId(1)),
        };
        let machining = Machining {
            back_drills: [Some(drill), None],
            ..Machining::default()
        };
        let turned = machining.turned_over(|l| LayerId(3 - l.0));
        let flipped = BackDrill {
            span: (LayerId(3), LayerId(2)),
            ..drill
        };
        assert_eq!(turned.back_drills, [None, Some(flipped)]);
    }

    #[test]
    fn back_drills_must_fit_the_hole_and_the_stack() {
        let board = board();
        let drill = |from, to| BackDrill {
            width: 600,
            span: (LayerId(from), LayerId(to)),
        };
        let fault = |top, bottom, span| {
            let machining = Machining {
                back_drills: [top, bottom],
                ..Machining::default()
            };
            board.back_drill_fault(&machining, span, 300)
        };
        let through = (LayerId(0), LayerId(3));
        assert_eq!(fault(None, Some(drill(3, 2)), through), None);
        assert_eq!(fault(Some(drill(0, 1)), Some(drill(3, 2)), through), None);
        assert!(
            fault(Some(drill(0, 2)), Some(drill(3, 2)), through).is_some(),
            "they meet"
        );
        assert!(
            fault(None, Some(drill(2, 1)), through).is_some(),
            "not from the outside"
        );
        assert!(fault(None, Some(drill(3, 0)), through).is_some(), "nothing left");
        assert!(
            fault(None, Some(drill(3, 2)), (LayerId(0), LayerId(1))).is_some(),
            "a blind via from the top"
        );
        let narrow = BackDrill {
            width: 300,
            ..drill(3, 2)
        };
        assert!(fault(None, Some(narrow), through).is_some(), "no wider than the hole");
    }

    #[test]
    fn the_stub_is_what_lies_before_the_next_copper() {
        let board = board();
        let back = BackDrill {
            width: 600,
            span: (LayerId(3), LayerId(2)),
        };
        assert_eq!(board.stub_left(&back), Some(4 * MM / 10));
        let to_the_end = BackDrill {
            span: (LayerId(0), LayerId(3)),
            ..back
        };
        assert_eq!(board.stub_left(&to_the_end), None);
    }

    #[test]
    fn a_mouth_reaches_as_deep_as_it_is_cut() {
        let recess = |depth, cone| Machining {
            recesses: [
                Some(Recess {
                    width: 2 * MM,
                    depth,
                    cone,
                }),
                None,
            ],
            ..Machining::default()
        };
        // The middle of the second layer is 0.55 mm down.
        assert_eq!(milled(recess(55 * MM / 100, None)), [Some(2 * MM), None, None, None]);
        assert_eq!(
            milled(recess(56 * MM / 100, None)),
            [Some(2 * MM), Some(2 * MM), None, None]
        );
        // A right angle loses as much on each side as it goes down, and is a point at 1 mm.
        let cone = milled(recess(0, Some(90.0)));
        assert_eq!((cone[0], cone[2], cone[3]), (Some(2 * MM), None, None));
        assert!(
            cone[1].is_some_and(|width| (width - 9 * MM / 10).abs() <= 1),
            "{cone:?}"
        );
    }
}
