//! What is drawn over the ground: where a return current can't go the way it would, and for the one that is looked at
//! the way that it goes instead.

use ecad_model::{LayerId, Point};

use super::Shown;
use crate::{
    simulate::signals::{Marks, Stroke},
    workspace::Workspace,
};

impl Workspace {
    /// The worst place of each net in the list, by its number there, and the thing that the user went to.
    pub(in crate::simulate) fn ground_marks(&self) -> Marks {
        let ground = &self.simulation.ground;
        let mut marks = Marks::default();
        // The board has moved on, and the marks would lie beside what they are about.
        let Some(found) = ground.found.as_ref().filter(|_| !ground.is_old) else {
            return marks;
        };
        let listed = self.listed_ways_back().iter().filter_map(|back| back.detours.first());
        marks.places = listed.map(|worst| (worst.layer, worst.at)).collect();
        let mut line = |stroke, layer: LayerId, points: &[Point]| marks.lines.push((stroke, layer, points.to_vec()));
        match ground.shown {
            Some(Shown::Return(n)) => {
                for detour in found.returns.get(n).iter().flat_map(|back| &back.detours) {
                    line(Stroke::Missing, detour.layer, &detour.over);
                    if let Some(way) = &detour.way {
                        line(Stroke::Round, detour.layer, &way.points);
                    }
                }
            }
            Some(Shown::Run(n)) => found
                .runs
                .get(n)
                .iter()
                .for_each(|run| line(Stroke::Partial, run.layer, &run.ends)),
            Some(Shown::Cut(n)) => found
                .cuts
                .get(n)
                .iter()
                .for_each(|cut| line(Stroke::Partial, cut.layer, &cut.ends)),
            None => {}
        }
        marks
    }

    /// Whether the way of a current is drawn round a cut, which nothing is in 3D.
    pub(in crate::simulate) fn shows_way_back(&self) -> bool {
        let ground = &self.simulation.ground;
        !self.is_in_3d() && !ground.is_old && matches!(ground.shown, Some(Shown::Return(_)))
    }
}
