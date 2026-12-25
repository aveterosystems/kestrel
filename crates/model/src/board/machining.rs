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
        Self {
            back_drills: self.back_drills.map(|drill| drill.map(turned)),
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
            roughness: None,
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
