//! Which nets are where, while all of them are still being moved about.
//!
//! Every net marks the places that its tracks and vias keep others from, for each brush. A place that is marked by
//! others can still be used, at a price, until the search is over.

use std::sync::Arc;

use ecad_model::{LayerId, NetId, Nm};

use super::brushes::{Brushes, Own, Track, Via, apart};
use super::grid::{Grid, Place};
use super::spacing::{Spacing, Squares, Stays};
use super::way::{Step, Way};
use crate::tool::{Drill, Tool};
use crate::world::World;

/// How far a brush keeps others away.
struct Reach {
    /// For each track brush and layer.
    tracks: Vec<Vec<Disc>>,
    /// For each via brush, on each layer where this is laid.
    vias: Vec<Vec<Disc>>,
}

/// The places round one, row by row: how far down, and how far to each side.
#[derive(Clone, Debug, Default)]
struct Disc(Vec<(i32, i32)>);

/// How far each brush keeps each other away. The same for all tries.
pub(super) struct Reaches {
    tracks: Vec<Reach>,
    vias: Vec<Reach>,
}

pub(super) struct Traffic {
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
}

impl Disc {
    fn new(squares: Squares) -> Self {
        let most = (f64::from(squares).sqrt().ceil()) as i32;
        let rows = (-most..=most).filter_map(|y| {
            let widest = (0..=most).rev().find(|x| x * x + y * y < squares)?;
            Some((y, widest))
        });
        Self(rows.collect())
    }
}

enum Kind<'a> {
    Track(&'a Track),
    Via(&'a Via),
}

impl Kind<'_> {
    fn tool(&self, layer: usize, layers: &[LayerId], net: NetId) -> Tool {
        match self {
            Self::Track(track) => Tool::Track(track.pen(layer, layers, net)),
            Self::Via(via) => Tool::Via(Drill { net, ..via.drill }),
        }
    }

    fn stays(&self) -> Stays {
        match self {
            Self::Track(_) => Stays::No,
            Self::Via(_) => Stays::Yes,
        }
    }
}

impl Reaches {
    pub fn new(world: &World, grid: &Grid, brushes: &Brushes) -> Self {
        let mut spacing = Spacing::default();
        let mut disc = |apart: Nm, a, b| Disc::new(spacing.squares(apart, grid.step, a, b));
        let layers = 0..grid.layers.len();
        let track = |n: usize| (brushes.tracks[n].nets.as_slice(), Kind::Track(&brushes.tracks[n]));
        let via = |n: usize| (brushes.vias[n].nets.as_slice(), Kind::Via(&brushes.vias[n]));
        let all: Vec<_> = (0..brushes.tracks.len())
            .map(track)
            .chain((0..brushes.vias.len()).map(via))
            .collect();
        let mut to = |(nets, own): &(&[NetId], Kind), (other_nets, other): &(&[NetId], Kind)| {
            // What the rules ask is between two nets, so a net that both are of does not stand for both.
            let pairs = nets.iter().flat_map(|&a| other_nets.iter().map(move |&b| (a, b)));
            let Some((a, b)) = pairs.clone().find(|(a, b)| a != b).or_else(|| pairs.clone().next()) else {
                return Vec::new();
            };
            let disc = layers.clone().map(|layer| {
                let (one, two) = (own.tool(layer, &grid.layers, a), other.tool(layer, &grid.layers, b));
                disc(apart(world, &one, &two, grid.layers[layer]), own.stays(), other.stays())
            });
            disc.collect::<Vec<Disc>>()
        };
        let mut reach_of = |own: &(&[NetId], Kind)| {
            let mut discs: Vec<_> = all.iter().map(|other| to(own, other)).collect();
            let vias = discs.split_off(brushes.tracks.len());
            Reach { tracks: discs, vias }
        };
        let mut tracks: Vec<Reach> = all.iter().map(&mut reach_of).collect();
        let vias = tracks.split_off(brushes.tracks.len());
        Self { tracks, vias }
    }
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
        self.mark(own, ways, |count| *count += 1);
    }

    pub fn remove(&mut self, own: &Own, ways: &[Way]) {
        self.mark(own, ways, |count| *count -= 1);
    }

    /// Marks each place once for the net, however many of its tracks are near.
    fn mark(&mut self, own: &Own, ways: &[Way], change: impl Fn(&mut u16)) {
        let (grid, reaches) = (self.grid.clone(), self.reaches.clone());
        let sheet = grid.sheet() as u32;
        let brush = |step: Step| match own.narrow {
            Some((narrow, _)) if step.is_narrow() => narrow,
            _ => own.wide,
        };
        for other in 0..self.tracks.len() + self.vias.len() {
            let on_via = other.checked_sub(self.tracks.len());
            self.round += 1;
            let mut paint = |place: Place, disc: &Disc, onto: usize| {
                let (_, x, y) = grid.split(place);
                for &(down, across) in &disc.0 {
                    let row = y + down;
                    if !(0..grid.height).contains(&row) {
                        continue;
                    }
                    let (from, to) = ((x - across).max(0), (x + across).min(grid.width - 1));
                    let start = grid.place(onto, from, row) as usize;
                    let cells = start..start + (to - from + 1) as usize;
                    let counts = match on_via {
                        Some(via) => &mut self.vias[via][cells.clone()],
                        None => &mut self.tracks[other][cells.clone()],
                    };
                    for (count, marked) in counts.iter_mut().zip(&mut self.marked[cells]) {
                        if *marked != self.round {
                            *marked = self.round;
                            change(count);
                        }
                    }
                }
            };
            for way in ways {
                for (n, &step) in way.0.iter().enumerate() {
                    // Where nothing leads on over a layer, the via alone counts.
                    let place = step.place();
                    let is_same_spot =
                        |other: Option<&Step>| other.is_some_and(|other| other.place() % sheet == place % sheet);
                    let before = n.checked_sub(1).and_then(|n| way.0.get(n));
                    if is_same_spot(before) && is_same_spot(way.0.get(n + 1)) {
                        continue;
                    }
                    let layer = (place / sheet) as usize;
                    let reach = &reaches.tracks[brush(step)];
                    match on_via {
                        Some(via) => paint(place, &reach.vias[via][layer], 0),
                        None => paint(place, &reach.tracks[other][layer], layer),
                    }
                }
                for spot in way.vias(&grid) {
                    let reach = &reaches.vias[own.via];
                    match on_via {
                        Some(via) => reach.vias[via].iter().for_each(|disc| paint(spot, disc, 0)),
                        None => {
                            let layers = reach.tracks[other].iter().enumerate();
                            layers.for_each(|(layer, disc)| paint(spot, disc, layer));
                        }
                    }
                }
            }
        }
    }

    /// The places of a way where it is too close to others, `own_marks` being how often the net itself is marked
    /// there: once while it is on the grid and not at all otherwise.
    pub fn clashes<'a>(&'a self, own: &'a Own, way: &'a Way, own_marks: u16) -> impl Iterator<Item = Place> + 'a {
        let sheet = self.grid.sheet() as u32;
        let of_tracks = way.0.iter().filter(move |step| {
            let brush = own
                .narrow
                .filter(|_| step.is_narrow())
                .map_or(own.wide, |(narrow, _)| narrow);
            self.tracks[brush][step.place() as usize] > own_marks
        });
        let of_vias = way
            .vias(&self.grid)
            .filter(move |&spot| self.vias[own.via][spot as usize] > own_marks);
        let layers = self.grid.layers.len() as u32;
        let of_vias = of_vias.flat_map(move |spot| (0..layers).map(move |layer| layer * sheet + spot));
        of_tracks.map(|step| step.place()).chain(of_vias)
    }
}
