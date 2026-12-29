//! The way back of supplies. Their current goes from part to part, often in an area and not along a track, so what
//! counts is the ground between those parts: the shortest way through it against the straight one.

use ecad_model::{NetId, Nm, PadKind, Point};

use super::bare::places_between;
use super::copper::is_ground_net;
use super::nets::OnNet;
use super::places::Foot;
use super::returns::Under;
use super::ways::shortest;
use super::{Detour, Return};

impl Under<'_> {
    /// Where the current of a supply can't go straight back from a part to the next one.
    pub fn supply_back(&self, net: NetId, on: &OnNet) -> Option<Return> {
        let mut parts: Vec<usize> = on.pads.iter().map(|(part, ..)| *part).collect();
        parts.dedup();
        let feet: Vec<Foot> = parts.into_iter().filter_map(|part| self.foot(part, on)).collect();
        let hops = tree(&feet).into_iter();
        let detours: Vec<Detour> = hops.filter_map(|[from, to]| self.detour_between(from, to)).collect();
        Return::new(net, true, detours)
    }

    fn detour_between(&self, from: Foot, to: Foot) -> Option<Detour> {
        // A part whose ground isn't joined yet is for the check of open connections.
        let way = shortest(self.copper, from.place, to.place, self.apart, Nm::MAX)?;
        let straight = from.at.distance(to.at) as i64;
        let grid = &self.copper.grid;
        let extra = way.length() - straight;
        if extra < 2 * grid.step {
            return None;
        }
        let line: Vec<Point> = places_between(from.at, to.at, grid.step).collect();
        let looked = line.iter().filter_map(|&at| {
            let square = grid.square(at)?;
            let mut on = (0..self.layers.len()).filter_map(|n| Some((n, self.openings[n].of(square)?)));
            Some((at, *self.cuts.get(&on.next()?)?))
        });
        let crossed: Vec<(Point, (usize, i64))> = looked.collect();
        let cut = crossed.iter().map(|(_, cut)| *cut).max_by_key(|cut| cut.1);
        let on_cut: Vec<Point> = crossed
            .iter()
            .filter(|(_, of)| Some(*of) == cut)
            .map(|(at, _)| *at)
            .collect();
        Some(Detour {
            at: on_cut.get(on_cut.len() / 2).copied().unwrap_or(line[line.len() / 2]),
            layer: self.copper.layers[from.place.0],
            over: vec![from.at, to.at],
            straight,
            extra: Some(extra),
            cut: cut.map(|cut| cut.0),
            way: Some(way),
        })
    }

    /// The ground layer beneath the ground pad of a part that is nearest to its pads on the supply.
    fn foot(&self, part: usize, on: &OnNet) -> Option<Foot> {
        let footprint = &self.board.footprints[part];
        let place = |pad: &ecad_model::Pad| footprint.place.apply(pad.at);
        let own: Vec<Point> = on
            .pads
            .iter()
            .filter(|pad| pad.0 == part)
            .map(|pad| place(pad.2))
            .collect();
        let away = |at: Point| own.iter().map(|pad| pad.distance(at)).fold(f64::MAX, f64::min);
        let pads = footprint.pads.iter();
        let grounds = pads.filter(|pad| pad.kind != PadKind::Unplated && is_ground_net(self.board, pad.net));
        let at = grounds.map(place).min_by(|a, b| away(*a).total_cmp(&away(*b)))?;
        self.nearest_ground(at, self.layers)
    }
}

/// The shortest lines that join all places, each to one that is joined already.
fn tree(feet: &[Foot]) -> Vec<[Foot; 2]> {
    let Some(&first) = feet.first() else { return vec![] };
    let mut open: Vec<(Foot, Foot)> = feet[1..].iter().map(|&foot| (foot, first)).collect();
    let mut out = vec![];
    while !open.is_empty() {
        let away = |(foot, to): &(Foot, Foot)| foot.at.distance(to.at);
        let nearest = (0..open.len()).min_by(|&a, &b| away(&open[a]).total_cmp(&away(&open[b])));
        let (foot, to) = open.swap_remove(nearest.unwrap_or(0));
        out.push([to, foot]);
        for (other, to) in &mut open {
            if other.at.distance(foot.at) < other.at.distance(to.at) {
                *to = foot;
            }
        }
    }
    out
}
