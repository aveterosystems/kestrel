//! How far tracks and vias keep others away, and the places round them that they cover.

use std::ops::Range;

use ecad_model::{LayerId, NetId, Nm};

use crate::many::board::grid::Grid;
use crate::many::board::rows::Rows;
use crate::many::board::spacing::{Spacing, Squares, Stays};
use crate::many::search::way::{Step, Way};
use crate::many::widths::brushes::{Brushes, Own, Track, Via, apart, standing_for};
use crate::tool::{Drill, Tool};
use crate::world::World;

/// How far a brush keeps others away.
pub(in crate::many) struct Reach {
    /// For each track brush and layer.
    tracks: Vec<Vec<Disc>>,
    /// For each via brush, on each layer where this is laid.
    vias: Vec<Vec<Disc>>,
}

/// The places round one, row by row: how far down, and how far to each side.
#[derive(Clone, Debug, Default, PartialEq)]
struct Disc(Vec<(i32, i32)>);

/// How far each brush keeps each other away. The same for all tries.
pub(in crate::many) struct Reaches {
    pub tracks: Vec<Reach>,
    pub vias: Vec<Reach>,
    /// How far the widest goes, in places.
    pub most: i32,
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

    /// The rows that it covers on its way along a straight run, each once: together they are as convex as it is itself.
    fn along(
        &self,
        grid: &Grid,
        run: &[Step],
        layer: usize,
        spans: &mut Vec<(i32, i32)>,
        onto: &mut impl FnMut(Range<usize>),
    ) {
        let (Some(first), Some(last)) = (run.first(), run.last()) else {
            return;
        };
        let (Some(&(up, _)), Some(&(down, _))) = (self.0.first(), self.0.last()) else {
            return;
        };
        let row_of = |step: &Step| grid.split(step.place()).2;
        let top = row_of(first).min(row_of(last)) + up;
        let bottom = row_of(first).max(row_of(last)) + down;
        spans.clear();
        spans.resize((bottom - top + 1) as usize, (i32::MAX, i32::MIN));
        for step in run {
            let (_, x, y) = grid.split(step.place());
            for &(down, across) in &self.0 {
                let span = &mut spans[(y + down - top) as usize];
                *span = (span.0.min(x - across), span.1.max(x + across));
            }
        }
        for (row, &(from, to)) in (top..).zip(&*spans) {
            let (from, to) = (from.max(0), to.min(grid.width - 1));
            if (0..grid.height).contains(&row) && from <= to {
                let start = grid.place(layer, from, row) as usize;
                onto(start..start + (to - from + 1) as usize);
            }
        }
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
            let one_net = || Some((*nets.first()?, *other_nets.first()?));
            let Some((a, b)) = standing_for(world, nets, other_nets).or_else(one_net) else {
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
        let discs = tracks
            .iter()
            .chain(&vias)
            .flat_map(|reach| reach.tracks.iter().chain(&reach.vias))
            .flatten();
        let most = discs.filter_map(|disc| Some(disc.0.last()?.0)).max().unwrap_or(0);
        Self { tracks, vias, most }
    }
}

/// Where one net is, for its own brushes: its usual and narrow track, and its usual and small via.
#[derive(Default)]
pub(in crate::many) struct Marks {
    pub on: [Vec<u32>; 4],
    /// What the marks of the net at hand read.
    pub round: u32,
}

impl Reaches {
    /// Whether a net keeps two brushes away alike, the tracks' first and then the vias'.
    pub fn keeps_alike(&self, own: &Own, one: usize, other: usize) -> bool {
        let tracks = self.tracks.len();
        let of = |reach: &Reach| match (one.checked_sub(tracks), other.checked_sub(tracks)) {
            (None, None) => reach.tracks[one] == reach.tracks[other],
            (Some(one), Some(other)) => reach.vias[one] == reach.vias[other],
            _ => false,
        };
        let own_tracks = [false, true].map(|is_narrow| &self.tracks[own.track(is_narrow)]);
        let own_vias = [false, true].map(|is_small| &self.vias[own.via(is_small)]);
        own_tracks.into_iter().chain(own_vias).all(of)
    }

    /// The same as [`Self::cover`], with each place once.
    pub fn rows(&self, grid: &Grid, own: &Own, ways: &[Way], brush: usize) -> Rows {
        let mut all = Vec::new();
        self.cover(grid, own, ways, brush, &mut |cells| all.push(cells));
        Rows::new(all)
    }

    /// The rows of places from which some ways of a net keep one brush, the tracks' first and then the vias'. The same
    /// place may be in several.
    pub fn cover(&self, grid: &Grid, own: &Own, ways: &[Way], brush: usize, onto: &mut impl FnMut(Range<usize>)) {
        let sheet = grid.sheet() as u32;
        let on_via = brush.checked_sub(self.tracks.len());
        let mut spans = Vec::new();
        let mut paint = |run: &[Step], disc: &Disc, layer: usize| disc.along(grid, run, layer, &mut spans, onto);
        for way in ways {
            let steps = &way.0;
            // Where nothing leads on over a layer, the via alone counts.
            let counts = |n: usize| {
                let is_same_spot =
                    |other: Option<&Step>| other.is_some_and(|other| other.place() % sheet == steps[n].place() % sheet);
                !(is_same_spot(n.checked_sub(1).and_then(|n| steps.get(n))) && is_same_spot(steps.get(n + 1)))
            };
            let mut first = 0;
            while first < steps.len() {
                let last = first + straight(&steps[first..], sheet);
                let run = &steps[first..last];
                let (step, is_one) = (run[0], run.len() == 1);
                if !is_one || counts(first) {
                    let layer = (step.place() / sheet) as usize;
                    let reach = &self.tracks[own.track(step.is_narrow())];
                    match on_via {
                        Some(via) => paint(run, &reach.vias[via][layer], 0),
                        None => paint(run, &reach.tracks[brush][layer], layer),
                    }
                }
                first = last;
            }
            for (spot, is_small) in way.vias(grid) {
                let (reach, spot) = (&self.vias[own.via(is_small)], [Step::new(spot, false)]);
                match on_via {
                    Some(via) => reach.vias[via].iter().for_each(|disc| paint(&spot, disc, 0)),
                    None => {
                        let layers = reach.tracks[brush].iter().enumerate();
                        layers.for_each(|(layer, disc)| paint(&spot, disc, layer));
                    }
                }
            }
        }
    }
}

/// How many steps at the beginning go on straight, on one layer and with one width.
fn straight(steps: &[Step], sheet: u32) -> usize {
    let by = |pair: &[Step]| i64::from(pair[1].place()) - i64::from(pair[0].place());
    let goes_on = |pair: &&[Step]| {
        pair[0].is_narrow() == pair[1].is_narrow()
            && pair[0].place() / sheet == pair[1].place() / sheet
            && pair[0].place() != pair[1].place()
            && by(pair) == by(&steps[..2])
    };
    1 + steps.windows(2).take_while(goes_on).count()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// A straight run is covered as one, with the places that its steps cover one by one.
    #[test]
    fn a_way_covers_what_its_places_cover_one_by_one() {
        let bounds = ecad_model::Rect::around(
            [(0, 0), (5, 5)].map(|(x, y)| ecad_model::Point::new(x * 1_000_000, y * 1_000_000)),
        );
        let grid = Grid::new(bounds, 0, &Default::default(), vec![LayerId(0), LayerId(31)]);
        let disc = || Disc::new(30);
        let one = || Reach {
            tracks: vec![vec![disc(), Disc::new(50)]; 1],
            vias: vec![vec![disc(), disc()]; 1],
        };
        let reaches = Reaches {
            tracks: vec![one()],
            vias: vec![one()],
            most: 7,
        };
        let own = Own {
            net: NetId(1),
            wide: 0,
            narrow: None,
            longest: None,
            via: 0,
            small_via: None,
            weight: 1.0,
        };
        // Along, slanted, back over itself, past the edge of the board, and down through a via.
        let places = [
            (0, 3, 9),
            (0, 4, 9),
            (0, 5, 10),
            (0, 5, 9),
            (0, 5, 8),
            (1, 5, 8),
            (1, 4, 8),
            (1, 3, 7),
            (1, 2, 7),
        ];
        let way = places.map(|(layer, x, y)| Step::new(grid.place(layer, x, y), false));
        let covered = |ways: &[Way], brush: usize| {
            let (mut all, mut painted) = (BTreeSet::new(), 0);
            reaches.cover(&grid, &own, ways, brush, &mut |cells| {
                painted += cells.len();
                all.extend(cells);
            });
            (all, painted)
        };
        for brush in 0..2 {
            let singly: Vec<Way> = way.iter().map(|&step| Way(vec![step])).collect();
            let down = Way(vec![way[4], way[5]]);
            let (all, painted) = covered(&[Way(way.to_vec())], brush);
            let (each, all_painted) = covered(&[singly, vec![down]].concat(), brush);
            assert_eq!(all, each, "brush {brush}");
            assert!(painted * 3 < all_painted * 2, "{painted} of {all_painted}");
        }
    }
}
