//! The way back of signals. At high frequency the return current runs in the ground right under the track. Where the
//! track goes over a cut it has to go round the end of that, or through vias to ground on another layer.

use std::collections::{HashMap, HashSet};

use ecad_model::{Board, NetId, Nm, Point};
use rayon::prelude::*;

use super::bare::{Bare, Web};
use super::copper::Copper;
use super::cuts::Openings;
use super::nets::OnNet;
use super::ways::{Place, shortest};
use super::{Detour, Return};

/// The ground of a board made ready to look for ways back in it.
pub(super) struct Under<'a> {
    pub board: &'a Board,
    pub copper: &'a Copper,
    /// The ground layers, as places in [`Copper::layers`], and the openings of each.
    pub layers: &'a [usize],
    pub openings: &'a [Openings],
    /// The length of each opening, as places in the list of all cuts.
    pub cuts: &'a HashMap<(usize, u32), (usize, Nm)>,
    /// From one copper layer to the next.
    pub apart: Nm,
}

impl Under<'_> {
    /// Every place where the return current of a signal has to leave its track.
    pub fn signal_back(&self, net: NetId, on: &OnNet) -> Option<Return> {
        let web = Web::new(self, on);
        let bare = web.bare().into_iter().filter(|bare| !self.is_own_ring(bare, net));
        let mut found: Vec<(Bare, Detour)> = bare
            .filter_map(|bare| Some((bare.clone(), self.detour(&bare, Nm::MAX / 4)?)))
            .collect();
        let mut tried = HashSet::new();
        while self.go_round_two(&web, &mut found, &mut tried) {}
        Return::new(net, false, found.into_iter().map(|(_, detour)| detour).collect())
    }

    /// Takes two stretches as one where the current goes round both cuts at once, with any between them, and says
    /// whether there were any. Pairs that aren't are kept in `tried`, by their nodes.
    fn go_round_two(&self, web: &Web, found: &mut Vec<(Bare, Detour)>, tried: &mut HashSet<[[usize; 2]; 2]>) -> bool {
        let nodes = |[a, b]: [usize; 2]| [found[a].0.nodes, found[b].0.nodes];
        let pairs = (0..found.len()).flat_map(|a| (a + 1..found.len()).map(move |b| [a, b]));
        let pairs: Vec<[usize; 2]> = pairs.filter(|pair| !tried.contains(&nodes(*pair))).collect();
        let first = pairs.par_iter().enumerate();
        let first = first.find_map_first(|(n, pair)| Some((n, self.both_at_once(web, found, *pair)?)));
        let known = first.as_ref().map_or(pairs.len(), |(n, _)| *n);
        tried.extend(pairs[..known].iter().map(|pair| nodes(*pair)));
        let Some((_, (both, detour))) = first else { return false };
        found.retain(|(bare, _)| !bare.over.is_subset(&both.over));
        found.push((both, detour));
        true
    }

    /// Two stretches as one, if the loop gets shorter for it. Round both cuts at once the current leaves the track
    /// between them too, though there is ground, and the loop is longer by twice that piece.
    fn both_at_once(&self, web: &Web, found: &[(Bare, Detour)], [a, b]: [usize; 2]) -> Option<(Bare, Detour)> {
        // Ground between them that is joined to nothing is no way back at all.
        let each = |detour: &Detour| detour.extra.unwrap_or(Nm::MAX / 4);
        let ([a, b], extra) = ([&found[a].0, &found[b].0], each(&found[a].1) + each(&found[b].1));
        let middle = |place: &Place| self.copper.grid.middle(place.1);
        let ends = a.ends.iter().flat_map(|a| b.ends.iter().map(move |b| (a, b)));
        let near = ends.map(|(a, b)| middle(a).distance(middle(b)) as Nm).min()?;
        if near > extra / 2 {
            return None;
        }
        let both = web.together(a, b, extra / 2)?;
        let within = found.iter().filter(|(bare, _)| bare.over.is_subset(&both.over));
        let apart: Nm = within.map(|(_, detour)| each(detour)).sum();
        let detour = self.detour(&both, apart)?;
        (detour.extra? < apart).then_some((both, detour))
    }

    /// `None` if the current goes on as if there was ground. A way that makes the loop longer by more than `most` may be
    /// taken for none.
    fn detour(&self, bare: &Bare, most: Nm) -> Option<Detour> {
        let straight = length(&bare.track);
        let most = (most + straight - 2 * bare.covered).max(0);
        let way = match bare.ends[0].0 == bare.ends[1].0 {
            true => shortest(self.copper, bare.ends[0], bare.ends[1], self.apart, most),
            false => return None,
        };
        let extra = way.as_ref().map(|way| way.length() - straight + 2 * bare.covered);
        // Two squares are as little as can be told apart.
        if extra.is_some_and(|extra| extra < 2 * self.copper.grid.step) {
            return None;
        }
        let cuts = bare.openings.iter().filter_map(|opening| self.cuts.get(opening));
        Some(Detour {
            at: middle(&bare.track),
            layer: self.copper.layers[bare.ends[0].0],
            over: bare.track.clone(),
            straight,
            extra,
            cut: cuts.max_by_key(|cut| cut.1).map(|cut| cut.0),
            way,
        })
    }

    /// What is under the tracks of a copper layer.
    pub fn beneath(&self, layer: usize) -> Beneath<'_> {
        let own = self.layers.iter().position(|on| *on == layer);
        Beneath {
            under: self,
            looked: own.into_iter().chain(self.references(layer)).collect(),
            references: self.references(layer),
        }
    }

    /// Whether there is nothing on the way but the clear rings round the net's own vias and pads.
    fn is_own_ring(&self, bare: &Bare, net: NetId) -> bool {
        let is_own = |&(layer, opening): &(usize, u32)| self.openings[layer].is_own_ring(opening, net);
        !bare.openings.is_empty() && bare.openings.iter().all(is_own)
    }

    /// The ground layers nearest to a copper layer, other than itself: one, or two that are equally near.
    fn references(&self, layer: usize) -> Vec<usize> {
        let others = || self.layers.iter().enumerate().filter(move |(_, on)| **on != layer);
        let nearest = others().map(|(_, on)| on.abs_diff(layer)).min();
        others()
            .filter(|(_, on)| Some(on.abs_diff(layer)) == nearest)
            .map(|(n, _)| n)
            .collect()
    }
}

/// What is under the tracks of one copper layer.
pub(super) struct Beneath<'a> {
    under: &'a Under<'a>,
    /// The ground layers where the current comes back, and those whose openings count: a track on a ground layer lies in
    /// one itself.
    references: Vec<usize>,
    looked: Vec<usize>,
}

impl Beneath<'_> {
    pub fn ground(&self, at: Point) -> Option<Place> {
        let square = self.under.copper.grid.square(at)?;
        let mut on = self.references.iter().map(|&n| self.under.layers[n]);
        Some((on.find(|&n| self.under.copper.ground[n][square])?, square))
    }

    pub fn opening(&self, at: Point) -> Option<(usize, u32)> {
        let square = self.under.copper.grid.square(at)?;
        let mut on = self.looked.iter();
        on.find_map(|&n| Some((n, self.under.openings[n].of(square)?)))
    }
}

pub(super) fn length(points: &[Point]) -> Nm {
    points.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>() as Nm
}

/// The place halfway along a line.
fn middle(points: &[Point]) -> Point {
    let half = length(points) / 2;
    let mut gone = 0;
    for w in points.windows(2) {
        gone += w[0].distance(w[1]) as Nm;
        if gone >= half {
            return w[1];
        }
    }
    points.last().copied().unwrap_or_default()
}
