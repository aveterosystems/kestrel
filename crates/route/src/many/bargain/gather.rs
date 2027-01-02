//! Tracks side by side. Once every net has its way, each is looked for again where running alone costs more than running
//! next to another track, at one distance all over the board. So those that go the same way end up as one bundle, and turn
//! together, and their vias stand in rows. Nets of one group do so from the first round on, but only with each other.

use std::sync::Arc;

use ecad_model::{LayerId, Nm};

use crate::many::board::grid::{Grid, Place, WAYS};
use crate::many::board::walls::Owner;
use crate::many::nets::groups::Groups;
use crate::many::search::way::Way;
use crate::many::widths::brushes::Brushes;
use crate::room::NOWHERE;
use crate::route::clearance;
use crate::tool::{Drill, Pen};
use crate::world::World;

/// How many times more a step costs that has no track beside it.
pub(in crate::many) const ALONE: f32 = 1.5;

/// How many times more a via costs that doesn't stand in a row with another.
pub(in crate::many) const STRAY: f32 = 1.5;

/// Which of the four lines through a place each of [`WAYS`] is on.
const LINE: [u8; 8] = [0, 0, 1, 1, 2, 3, 3, 2];

/// How many steps away the next track of a bundle is, for tracks along the grid and for slanted ones, on each layer.
pub(in crate::many) type Pitch = Vec<(i32, i32)>;

/// The pitch of each kind of track: as much gap as the track is wide, or as the rules ask for.
pub(in crate::many) fn pitches(world: &World, grid: &Grid, brushes: &Brushes) -> Vec<Pitch> {
    let steps = |length: f64| (length / grid.step as f64).ceil() as i32;
    let of_brush = brushes.tracks.iter().map(|brush| {
        let on = |(n, &width): (usize, &Nm)| {
            let gap = brush
                .nets
                .first()
                .map_or(0, |&net| clearance(world, brush.pen(n, &grid.layers, net), NOWHERE));
            let pitch = (width + gap.max(width)) as f64;
            (steps(pitch), steps(pitch * std::f64::consts::SQRT_2))
        };
        brush.widths.iter().enumerate().map(on).collect()
    });
    of_brush.collect()
}

/// How many steps away the next via of a row is, for each kind of via: as close as the rules let two nets be.
pub(in crate::many) fn rows(world: &World, grid: &Grid, brushes: &Brushes) -> Vec<(i32, i32)> {
    let steps = |length: f64| (length / grid.step as f64).ceil() as i32;
    let of_brush = brushes.vias.iter().map(|brush| {
        let Drill { net, size, .. } = brush.drill;
        let gap = |&layer: &LayerId| {
            let pen = Pen {
                net,
                width: size,
                layer,
            };
            clearance(world, pen, NOWHERE)
        };
        let gap = grid.layers.iter().map(gap).max().unwrap_or(0);
        let pitch = (size + gap) as f64;
        (steps(pitch), steps(pitch / std::f64::consts::SQRT_2))
    });
    of_brush.collect()
}

/// Which net has a track through each place, and along which lines. And which has a via at each spot.
#[derive(Default)]
pub(in crate::many) struct Bundles {
    tracks: Vec<(Owner, u8)>,
    vias: Vec<Owner>,
    /// Those that run together while nets still bargain. `None` once each runs beside any other.
    groups: Option<Arc<Groups>>,
}

impl Bundles {
    pub fn new(grid: &Grid, groups: Option<Arc<Groups>>) -> Self {
        Self {
            groups,
            tracks: vec![(0, 0); grid.len()],
            vias: vec![0; grid.sheet()],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    /// Whether each net runs beside any other.
    pub fn are_for_all(&self) -> bool {
        !self.is_empty() && self.groups.is_none()
    }

    fn has_others(&self, me: Owner) -> bool {
        self.groups.as_ref().is_none_or(|groups| groups.place(me).is_some())
    }

    fn goes_with(&self, me: Owner, other: Owner) -> bool {
        let is_together = |groups: &Arc<Groups>| groups.are_together(me, other);
        other != 0 && other != me && self.groups.as_ref().is_none_or(is_together)
    }

    pub fn add(&mut self, grid: &Grid, me: Owner, ways: &[Way]) {
        for (spot, _) in ways.iter().flat_map(|way| way.vias(grid)) {
            self.vias[spot as usize] = me;
        }
        for pair in ways.iter().flat_map(|way| way.0.windows(2)) {
            let (from, to) = (pair[0].place(), pair[1].place());
            let ((_, ax, ay), (_, bx, by)) = (grid.split(from), grid.split(to));
            let Some(way) = WAYS.iter().position(|way| *way == (bx - ax, by - ay)) else {
                continue;
            };
            for place in [from, to] {
                let at = &mut self.tracks[place as usize];
                let lines = if at.0 == me { at.1 } else { 0 };
                *at = (me, lines | 1 << LINE[way]);
            }
        }
    }

    pub fn remove(&mut self, grid: &Grid, ways: &[Way]) {
        let places = ways.iter().flat_map(Way::places);
        places.for_each(|place| self.tracks[place as usize] = (0, 0));
        let vias = ways.iter().flat_map(|way| way.vias(grid));
        vias.for_each(|(spot, _)| self.vias[spot as usize] = 0);
    }

    /// How many times more a via costs at a spot, for a kind of via with rows like that.
    pub fn via_times(&self, grid: &Grid, me: Owner, (straight, slanted): (i32, i32), spot: Place) -> f32 {
        if !self.has_others(me) {
            return 1.0;
        }
        let (_, x, y) = grid.split(spot);
        let is_beside = |(dx, dy): (i32, i32)| {
            let far = if dx == 0 || dy == 0 { straight } else { slanted };
            let (x, y) = (x + dx * far, y + dy * far);
            grid.holds(x, y) && self.goes_with(me, self.vias[grid.place(0, x, y) as usize])
        };
        if WAYS.into_iter().any(is_beside) { 1.0 } else { STRAY }
    }

    /// How many times more a step that way to a place costs, for a net with that pitch.
    pub fn times(&self, grid: &Grid, me: Owner, pitch: &Pitch, to: Place, way: usize) -> f32 {
        if !self.has_others(me) {
            return 1.0;
        }
        let (layer, x, y) = grid.split(to);
        let (straight, slanted) = pitch[layer];
        let line = LINE[way];
        let (dx, dy) = match line {
            0 => (0, straight),
            1 => (straight, 0),
            _ => (slanted, 0),
        };
        let is_beside = |(x, y): (i32, i32)| {
            grid.holds(x, y) && {
                let (net, lines) = self.tracks[grid.place(layer, x, y) as usize];
                lines & (1 << line) != 0 && self.goes_with(me, net)
            }
        };
        let sides = [(x + dx, y + dy), (x - dx, y - dy)];
        if sides.into_iter().any(is_beside) { 1.0 } else { ALONE }
    }
}

#[cfg(test)]
mod tests {
    use ecad_model::{LayerId, NetId, Point, Rect, mm};

    use super::*;
    use crate::many::search::way::Step;

    /// One net going right along a row on the upper layer, and down through a via at its end.
    fn beside_one() -> (Grid, Bundles) {
        let bounds = Rect::around([Point::default(), Point::new(mm(10.0), mm(10.0))]);
        let grid = Grid::new(bounds, 0, &Default::default(), vec![LayerId(0), LayerId(31)]);
        let mut bundles = Bundles::new(&grid, None);
        let steps = [(0, 20, 50), (0, 21, 50), (0, 22, 50), (1, 22, 50)];
        let steps = steps.map(|(layer, x, y)| Step::new(grid.place(layer, x, y), false));
        bundles.add(&grid, 1, &[Way(steps.to_vec())]);
        (grid, bundles)
    }

    #[test]
    fn a_step_is_cheaper_beside_the_track_of_another_net_that_goes_the_same_way() {
        let (grid, mut bundles) = beside_one();
        let pitch = vec![(8, 12); 2];
        let right = WAYS.iter().position(|way| *way == (1, 0)).unwrap();
        let down = WAYS.iter().position(|way| *way == (0, 1)).unwrap();
        let times = |bundles: &Bundles, me, y, way| bundles.times(&grid, me, &pitch, grid.place(0, 21, y), way);
        assert_eq!(
            (times(&bundles, 2, 58, right), times(&bundles, 2, 42, right)),
            (1.0, 1.0)
        );
        assert_eq!(times(&bundles, 2, 59, right), ALONE, "not at the pitch");
        assert_eq!(times(&bundles, 2, 58, down), ALONE, "across it");
        assert_eq!(times(&bundles, 1, 58, right), ALONE, "beside itself");
        let steps = [(0, 20, 50), (0, 21, 50), (0, 22, 50), (1, 22, 50)];
        let steps = steps.map(|(layer, x, y)| Step::new(grid.place(layer, x, y), false));
        bundles.remove(&grid, &[Way(steps.to_vec())]);
        assert_eq!(times(&bundles, 2, 58, right), ALONE);
    }

    #[test]
    fn while_nets_bargain_those_of_a_group_run_only_beside_each_other() {
        let (grid, mut bundles) = beside_one();
        let groups = [vec![NetId(1), NetId(2)], vec![NetId(3)]];
        bundles.groups = Some(Arc::new(Groups::new(&groups)));
        let right = WAYS.iter().position(|way| *way == (1, 0)).unwrap();
        let times = |me| bundles.times(&grid, me, &vec![(8, 12); 2], grid.place(0, 21, 58), right);
        assert_eq!((times(2), times(3), times(4)), (1.0, ALONE, 1.0));
        let via = |me| bundles.via_times(&grid, me, (12, 9), grid.place(0, 34, 50));
        let astray = |me| bundles.via_times(&grid, me, (12, 9), grid.place(0, 33, 50));
        assert_eq!((via(2), via(3), astray(4)), (1.0, STRAY, 1.0));
    }

    #[test]
    fn a_via_is_cheaper_in_a_row_with_that_of_another_net() {
        let (grid, bundles) = beside_one();
        let times = |me, x, y| bundles.via_times(&grid, me, (12, 9), grid.place(0, x, y));
        assert_eq!((times(2, 34, 50), times(2, 22, 38), times(2, 31, 59)), (1.0, 1.0, 1.0));
        assert_eq!((times(2, 33, 50), times(1, 34, 50)), (STRAY, STRAY));
    }
}
