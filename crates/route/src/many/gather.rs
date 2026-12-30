//! Tracks side by side. Once every net has its way, each is looked for again where running alone costs more than running
//! next to another track, at one distance all over the board. So those that go the same way end up as one bundle, and turn
//! together.

use ecad_model::Nm;

use super::brushes::Brushes;
use super::grid::{Grid, Place, WAYS};
use super::walls::Owner;
use super::way::Way;
use crate::room::NOWHERE;
use crate::route::clearance;
use crate::world::World;

/// How many times more a step costs that has no track beside it.
pub(super) const ALONE: f32 = 1.5;

/// Which of the four lines through a place each of [`WAYS`] is on.
const LINE: [u8; 8] = [0, 0, 1, 1, 2, 3, 3, 2];

/// How many steps away the next track of a bundle is, for tracks along the grid and for slanted ones, on each layer.
pub(super) type Pitch = Vec<(i32, i32)>;

/// The pitch of each kind of track: as much gap as the track is wide, or as the rules ask for.
pub(super) fn pitches(world: &World, grid: &Grid, brushes: &Brushes) -> Vec<Pitch> {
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

/// Which net has a track through each place, and along which lines.
#[derive(Default)]
pub(super) struct Bundles(Vec<(Owner, u8)>);

impl Bundles {
    pub fn new(grid: &Grid) -> Self {
        Self(vec![(0, 0); grid.len()])
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn add(&mut self, grid: &Grid, me: Owner, ways: &[Way]) {
        for pair in ways.iter().flat_map(|way| way.0.windows(2)) {
            let (from, to) = (pair[0].place(), pair[1].place());
            let ((_, ax, ay), (_, bx, by)) = (grid.split(from), grid.split(to));
            let Some(way) = WAYS.iter().position(|way| *way == (bx - ax, by - ay)) else {
                continue;
            };
            for place in [from, to] {
                let at = &mut self.0[place as usize];
                let lines = if at.0 == me { at.1 } else { 0 };
                *at = (me, lines | 1 << LINE[way]);
            }
        }
    }

    pub fn remove(&mut self, ways: &[Way]) {
        let places = ways.iter().flat_map(Way::places);
        places.for_each(|place| self.0[place as usize] = (0, 0));
    }

    /// How many times more a step that way to a place costs, for a net with that pitch.
    pub fn times(&self, grid: &Grid, me: Owner, pitch: &Pitch, to: Place, way: usize) -> f32 {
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
                let (net, lines) = self.0[grid.place(layer, x, y) as usize];
                net != 0 && net != me && lines & (1 << line) != 0
            }
        };
        let sides = [(x + dx, y + dy), (x - dx, y - dy)];
        if sides.into_iter().any(is_beside) { 1.0 } else { ALONE }
    }
}
