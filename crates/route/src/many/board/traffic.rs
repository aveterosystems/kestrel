//! Which nets are where, while all of them are still being moved about.
//!
//! Every net marks the places that its tracks and vias keep others from, for each brush. A place that is marked by
//! others can still be used, at a price, until the search is over.

use std::sync::Arc;

use crate::many::bargain::gather::Bundles;
use crate::many::board::grid::{Grid, Place, Window};
use crate::many::board::reach::{Marks, Reaches};
use crate::many::board::walls::owner;
use crate::many::search::way::Way;
use crate::many::widths::brushes::Own;

pub(in crate::many) struct Traffic {
    grid: Arc<Grid>,
    reaches: Arc<Reaches>,
    /// For each track brush, how many nets keep it from each place.
    tracks: Vec<Vec<u16>>,
    /// The same for each via brush, on one sheet, as a via is on all layers.
    vias: Vec<Vec<u16>>,
    /// What each place costs more, as nets have met there before.
    pub history: Vec<f32>,
    /// Which places the net at hand has marked already.
    marked: Vec<u32>,
    round: u32,
    /// Which tracks are where, once they are laid side by side. Empty before that.
    pub bundles: Bundles,
}

impl Traffic {
    pub fn new(grid: Arc<Grid>, reaches: Arc<Reaches>) -> Self {
        let (sheet, all) = (grid.sheet(), grid.len());
        Self {
            tracks: vec![vec![0; all]; reaches.tracks.len()],
            vias: vec![vec![0; sheet]; reaches.vias.len()],
            history: vec![0.0; all],
            marked: vec![0; all],
            round: 0,
            bundles: Bundles::default(),
            grid,
            reaches,
        }
    }

    /// How many nets keep a track brush from a place.
    pub fn on_track(&self, brush: usize) -> &[u16] {
        &self.tracks[brush]
    }

    /// How many nets keep a via brush from each place of a sheet.
    pub fn on_via(&self, brush: usize) -> &[u16] {
        &self.vias[brush]
    }

    pub fn add(&mut self, own: &Own, ways: &[Way]) {
        self.mark(own, ways, &[], |count| *count += 1);
        if !self.bundles.is_empty() {
            self.bundles.add(&self.grid, owner(own.net), ways);
        }
    }

    pub fn remove(&mut self, own: &Own, ways: &[Way]) {
        self.mark(own, ways, &[], |count| *count -= 1);
        if !self.bundles.is_empty() {
            self.bundles.remove(&self.grid, ways);
        }
    }

    /// Puts other ways of a net in the place of those that it has.
    pub fn change(&mut self, own: &Own, before: &[Way], after: &[Way]) {
        let (gone, new): (Vec<&Way>, Vec<&Way>) = (
            before.iter().filter(|way| !after.contains(way)).collect(),
            after.iter().filter(|way| !before.contains(way)).collect(),
        );
        if gone.is_empty() && new.is_empty() {
            return;
        }
        let grid = self.grid.clone();
        let changed = gone.iter().chain(&new);
        let boxes: Vec<Window> = changed
            .map(|way| grid.round(way.places()).grown(2 * self.reaches.most, &grid))
            .collect();
        let near: Vec<Way> = before
            .iter()
            .filter(|way| {
                after.contains(way) && {
                    let own = grid.round(way.places());
                    boxes.iter().any(|one| one.meets(own))
                }
            })
            .cloned()
            .collect();
        let owned = |ways: Vec<&Way>| ways.into_iter().cloned().collect::<Vec<Way>>();
        self.mark(own, &owned(gone), &near, |count| *count -= 1);
        self.mark(own, &owned(new), &near, |count| *count += 1);
        if !self.bundles.is_empty() {
            self.bundles.remove(&self.grid, before);
            self.bundles.add(&self.grid, owner(own.net), after);
        }
    }

    /// Marks each place once for the net, however many of its tracks are near, but for those near others that stay.
    fn mark(&mut self, own: &Own, ways: &[Way], stay: &[Way], change: impl Fn(&mut u16)) {
        let (grid, reaches) = (self.grid.clone(), self.reaches.clone());
        for other in 0..self.tracks.len() + self.vias.len() {
            self.round += 1;
            let round = self.round;
            let marked = &mut self.marked;
            reaches.cover(&grid, own, stay, other, &mut |cells| marked[cells].fill(round));
            let counts = match other.checked_sub(self.tracks.len()) {
                Some(via) => &mut self.vias[via],
                None => &mut self.tracks[other],
            };
            reaches.cover(&grid, own, ways, other, &mut |cells| {
                for (count, marked) in counts[cells.clone()].iter_mut().zip(&mut marked[cells]) {
                    if *marked != round {
                        *marked = round;
                        change(count);
                    }
                }
            });
        }
    }

    /// Marks where a net itself is, for its own brushes.
    pub fn mark_own(&self, own: &Own, ways: &[Way], marks: &mut Marks) {
        marks.round += 1;
        let round = marks.round;
        let vias = [own.via(false), own.via(true)].map(|via| via + self.tracks.len());
        let all = [own.track(false), own.track(true), vias[0], vias[1]];
        for (brush, on) in all.into_iter().zip(&mut marks.on) {
            let is_via = brush >= self.tracks.len();
            on.resize(if is_via { self.grid.sheet() } else { self.grid.len() }, 0);
            self.reaches
                .cover(&self.grid, own, ways, brush, &mut |cells| on[cells].fill(round));
        }
    }

    /// How many others are in the way of a net, summed over its places. Without marks of its own it is on the grid.
    pub fn met(&self, own: &Own, ways: &[Way], marks: Option<&Marks>) -> u64 {
        let others = |all: &[u16], at: usize, brush: usize| {
            let is_own = marks.is_none_or(|marks| marks.on[brush][at] == marks.round);
            u64::from(all[at] - u16::from(is_own))
        };
        let of_way = |way: &Way| {
            let tracks = way.0.iter().map(|step| {
                let is_narrow = step.is_narrow();
                others(
                    &self.tracks[own.track(is_narrow)],
                    step.place() as usize,
                    usize::from(is_narrow),
                )
            });
            let vias = way.vias(&self.grid).map(|(spot, is_small)| {
                others(&self.vias[own.via(is_small)], spot as usize, 2 + usize::from(is_small))
            });
            tracks.sum::<u64>() + vias.sum::<u64>()
        };
        ways.iter().map(of_way).sum()
    }

    /// The places of a way where it is too close to others, `own_marks` being how often the net itself is marked
    /// there: once while it is on the grid and not at all otherwise.
    pub fn clashes<'a>(&'a self, own: &'a Own, way: &'a Way, own_marks: u16) -> impl Iterator<Item = Place> + 'a {
        let sheet = self.grid.sheet() as u32;
        let of_tracks = way
            .0
            .iter()
            .filter(move |step| self.tracks[own.track(step.is_narrow())][step.place() as usize] > own_marks);
        let of_vias = way
            .vias(&self.grid)
            .filter(move |&(spot, is_small)| self.vias[own.via(is_small)][spot as usize] > own_marks);
        let layers = self.grid.layers.len() as u32;
        let of_vias = of_vias.flat_map(move |(spot, _)| (0..layers).map(move |layer| layer * sheet + spot));
        of_tracks.map(|step| step.place()).chain(of_vias)
    }
}
