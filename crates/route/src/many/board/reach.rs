//! How far tracks and vias keep others away, and the places round them that they cover.

use std::ops::Range;

use ecad_model::{LayerId, NetId, Nm};

use crate::many::board::grid::{Grid, Place};
use crate::many::board::spacing::{Spacing, Squares, Stays};
use crate::many::search::way::{Step, Way};
use crate::many::widths::brushes::{Brushes, Own, Track, Via, apart};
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
#[derive(Clone, Debug, Default)]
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
            let Some((a, b)) = standing_for(world, nets, other_nets) else {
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

/// One of some nets and one of others, by which the rules are asked for all of them. What they ask is between two nets, so
/// a net that both are of doesn't stand for both. Nor do the halves of a differential pair stand for others, as they may
/// be closer to each other.
fn standing_for(world: &World, nets: &[NetId], others: &[NetId]) -> Option<(NetId, NetId)> {
    let pairs = || nets.iter().flat_map(|&a| others.iter().map(move |&b| (a, b)));
    let is_one_pair = |a, b| world.rules().pair(a).is_some_and(|pair| pair.other == b);
    let strangers = pairs().find(|&(a, b)| a != b && !is_one_pair(a, b));
    let two = strangers.or_else(|| pairs().find(|(a, b)| a != b));
    two.or_else(|| pairs().next())
}

/// Where one net is, for its own brushes: its usual and narrow track, and its usual and small via.
#[derive(Default)]
pub(in crate::many) struct Marks {
    pub on: [Vec<u32>; 4],
    /// What the marks of the net at hand read.
    pub round: u32,
}

impl Reaches {
    /// The rows of places from which some ways of a net keep one brush, the tracks' first and then the vias'. The same
    /// place may be in several.
    pub fn cover(&self, grid: &Grid, own: &Own, ways: &[Way], brush: usize, onto: &mut impl FnMut(Range<usize>)) {
        let sheet = grid.sheet() as u32;
        let on_via = brush.checked_sub(self.tracks.len());
        let mut paint = |place: Place, disc: &Disc, layer: usize| {
            let (_, x, y) = grid.split(place);
            for &(down, across) in &disc.0 {
                let row = y + down;
                if !(0..grid.height).contains(&row) {
                    continue;
                }
                let (from, to) = ((x - across).max(0), (x + across).min(grid.width - 1));
                let start = grid.place(layer, from, row) as usize;
                onto(start..start + (to - from + 1) as usize);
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
                let reach = &self.tracks[own.track(step.is_narrow())];
                match on_via {
                    Some(via) => paint(place, &reach.vias[via][layer], 0),
                    None => paint(place, &reach.tracks[brush][layer], layer),
                }
            }
            for (spot, is_small) in way.vias(grid) {
                let reach = &self.vias[own.via(is_small)];
                match on_via {
                    Some(via) => reach.vias[via].iter().for_each(|disc| paint(spot, disc, 0)),
                    None => {
                        let layers = reach.tracks[brush].iter().enumerate();
                        layers.for_each(|(layer, disc)| paint(spot, disc, layer));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::DesignSettings;
    use ecad_rules::Rules;

    use super::*;
    use crate::sketch;

    #[test]
    fn halves_of_a_pair_stand_for_no_others() {
        let mut board = sketch::board(2, 3);
        let nets = Arc::make_mut(&mut board.nets);
        (nets[1].name, nets[2].name) = ("D_P".into(), "D_N".into());
        let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Default::default());
        let world = World::new(Arc::new(rules));
        let of = |nets: &[u32], others: &[u32]| {
            let [nets, others] = [nets, others].map(|some| some.iter().copied().map(NetId).collect::<Vec<_>>());
            standing_for(&world, &nets, &others).map(|(a, b)| (a.0, b.0))
        };
        assert_eq!(of(&[1, 2, 3], &[1, 2, 3]), Some((1, 3)));
        assert_eq!(of(&[1, 2], &[1, 2]), Some((1, 2)), "there are no others");
        assert_eq!(of(&[3], &[3]), Some((3, 3)));
    }
}
