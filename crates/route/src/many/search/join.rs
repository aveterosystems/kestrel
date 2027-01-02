//! Joins the pieces of one net, with vias that keep away from each other.

use std::collections::BTreeSet;

use ecad_model::Point;

use crate::many::bargain::rounds::Net;
use crate::many::bargain::settle::price_of;
use crate::many::board::grid::{Grid, Place, Window};
use crate::many::board::ground::Ground;
use crate::many::board::reach::Marks;
use crate::many::board::traffic::Traffic;
use crate::many::nets::pieces::{groups, trim};
use crate::many::search::field::Field;
use crate::many::search::prices::Prices;
use crate::many::search::seek::{Errand, Seeker, Spots};
use crate::many::search::way::Way;
use crate::many::widths::chain::Necks;

/// What a way may cost, and whether it may go through others.
#[derive(Clone, Copy, Debug)]
pub(in crate::many) struct Limits {
    /// How much more each other net in the way costs. `None` when others are walls.
    pub pressure: Option<f32>,
    pub most: f32,
    /// How many places a search looks at before it gives up.
    pub most_work: u64,
    /// Whether it is worth the time to look for a good way at once, also through others.
    pub is_careful: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            pressure: None,
            most: f32::MAX,
            most_work: u64::MAX,
            is_careful: false,
        }
    }
}

/// The ways that a net has already, the necks in them, and what it keeps off.
pub(in crate::many) type Has<'a> = (&'a [Way], &'a Necks, &'a [Place]);

/// How far round the two ends the search looks at first, in nanometres.
const NEAR: i64 = 3_000_000;
/// So often a way is looked for again when its own vias are too close to each other.
const VIA_TRIES: usize = 4;
/// So many places are looked at round either end at first when a way is looked for on the whole board.
const POCKET: u64 = 25_000;

/// What it takes to look for the ways of one net, which changes nothing on the grid. So several can look at once, each
/// with a memory of its own.
pub(in crate::many) struct Search<'a> {
    pub ground: &'a Ground,
    pub prices: &'a Prices,
    pub traffic: &'a Traffic,
    /// Round the places of its own vias, for each via brush.
    pub beside: &'a [Vec<(i32, i32)>],
    pub seeker: &'a mut Seeker,
    /// Where the net itself is, if it is still on the grid.
    pub own: Option<&'a Marks>,
}

impl Search<'_> {
    /// Joins the pieces of a net one after the other, the nearest first. The net itself must not be on the grid.
    ///
    /// Once it costs too much it is given up, and what is left stays open.
    pub fn whole(&mut self, n: usize, limits: Limits) -> Net {
        let net = self.passing(n, limits);
        if let Some(net) = net.filter(|net| net.open.is_empty() || limits.most < f32::MAX) {
            return net;
        }
        let line = &self.ground.lines[n];
        let mut net = self.some(n, (0..line.pieces.len()).collect(), limits);
        net.passes_in_vain = line.passed.is_some() && limits.pressure.is_some();
        net
    }

    /// Joins some of its pieces to the first of them.
    pub fn some(&mut self, n: usize, mut left: Vec<usize>, limits: Limits) -> Net {
        if left.is_empty() {
            return Net::default();
        }
        let first = &self.ground.lines[n].pieces[left.remove(0)];
        self.grow(n, Net::default(), (first.spots(), first.at.clone()), left, limits, &[])
    }

    /// Joins pieces of a net to some places of it, the nearest first, and keeps off others. `at` is where those are.
    pub(in crate::many) fn grow(
        &mut self,
        n: usize,
        mut net: Net,
        (mut tree, at): (Spots, Vec<Point>),
        mut left: Vec<usize>,
        mut limits: Limits,
        keep_off: &[Place],
    ) -> Net {
        let line = &self.ground.lines[n];
        let grid = self.ground.grid.clone();
        let mut necks = Necks::new(line, &grid, &net.ways);
        // How far each piece is from what is joined already.
        let near = |piece: usize, to: &[Point]| {
            let pairs = line.pieces[piece]
                .at
                .iter()
                .flat_map(|a| to.iter().map(|b| a.distance(*b)));
            pairs.fold(f64::MAX, f64::min)
        };
        let mut far: Vec<f64> = (0..line.pieces.len()).map(|piece| near(piece, &at)).collect();
        while let Some(next) = (0..left.len()).min_by(|&a, &b| far[left[a]].total_cmp(&far[left[b]])) {
            let piece = left.remove(next);
            let to = &line.pieces[piece];
            let Some(way) = self.join(n, &tree, &to.spots(), limits, (&net.ways, &necks, keep_off)) else {
                net.open.push(piece);
                if limits.most < f32::MAX {
                    net.open.append(&mut left);
                }
                continue;
            };
            limits.most -= self.price_of(n, std::slice::from_ref(&way));
            // A few of its places stand for all of it.
            let some = way.places().step_by((way.0.len() / 8).max(1));
            let mut added: Vec<_> = some.map(|place| grid.point_of(place)).collect();
            added.extend(&to.at);
            left.iter()
                .for_each(|&piece| far[piece] = far[piece].min(near(piece, &added)));
            tree.places.extend(way.places());
            tree.add(to);
            necks.add(line, &grid, &way);
            net.ways.push(way);
        }
        net
    }

    /// A net with its open pieces joined to these ways, as far as can be. It must not be on the grid itself.
    pub(in crate::many) fn repaired(&mut self, n: usize, mut ways: Vec<Way>, mut limits: Limits) -> Net {
        let line = &self.ground.lines[n];
        // Its ways hang on each other's order, so one alone can't be laid again.
        if line.passed.is_some() {
            return self.whole(n, limits);
        }
        trim(line, &mut ways, &self.ground.pours);
        limits.most -= self.price_of(n, &ways);
        let mut necks = Necks::new(line, &self.ground.grid, &ways);
        let mut open = Vec::new();
        // What had no way at any price has none either once another group is joined.
        let mut shut_in: BTreeSet<usize> = BTreeSet::new();
        loop {
            let groups = groups(line, &ways, &self.ground.pours);
            let Some((main, rest)) = groups.split_first() else {
                break;
            };
            open = rest.iter().filter_map(|group| group.pieces.first().copied()).collect();
            let from = main.spots(line, &ways);
            let way = rest.iter().find_map(|group| {
                let first = group.pieces.first();
                if first.is_some_and(|first| shut_in.contains(first)) {
                    return None;
                }
                let way = self.join(n, &from, &group.spots(line, &ways), limits, (&ways, &necks, &[]));
                if way.is_none() && limits.most == f32::MAX {
                    shut_in.extend(first);
                }
                way
            });
            let Some(way) = way else { break };
            limits.most -= self.price_of(n, std::slice::from_ref(&way));
            necks.add(line, &self.ground.grid, &way);
            ways.push(way);
        }
        trim(line, &mut ways, &self.ground.pours);
        Net {
            ways,
            open,
            ..Net::default()
        }
    }

    /// A way between two groups of places, looked for near them first.
    pub fn join(&mut self, n: usize, a: &Spots, b: &Spots, limits: Limits, has: Has) -> Option<Way> {
        // An area is only looked for, as starting from every place in it would take too long.
        let (from, to) = if b.pours.is_empty() && !a.pours.is_empty() {
            (b, a)
        } else {
            (a, b)
        };
        if from.places.is_empty() || to.places.is_empty() {
            return None;
        }
        let grid = self.ground.grid.clone();
        let near = (NEAR / grid.step) as i32;
        let goal = to.window(&grid, &self.ground.pours);
        let ends = if to.pours.is_empty() {
            goal.union(grid.round([nearest(&grid, &from.places, goal)]))
        } else {
            // Without the nearest copper in it, all of the first window is looked through in vain.
            let start = grid.round(from.places.iter().copied());
            let end = to.nearest_to(start, &grid, &self.ground.pours);
            end.map_or(start, |(_, end)| start.union(end))
        };
        for window in [ends.grown(near, &grid), ends.grown(4 * near, &grid), grid.all()] {
            let is_all = window == grid.all();
            let found = if is_all && limits.pressure.is_none() && to.pours.is_empty() {
                self.on_whole_board(n, (from, to), limits, has)
            } else {
                self.within(n, &from.places, to, window, limits, has)
            };
            // A way through others isn't the cheapest there is, but it is laid again anyway.
            if found.is_some() || is_all || !self.may_go_further(n, (from, to), window, limits, (has.1, has.2)) {
                return found;
            }
        }
        None
    }

    /// Whether a larger window may have a way where this one had none. It has none if either end is shut in within it.
    fn may_go_further(
        &mut self,
        n: usize,
        (from, to): (&Spots, &Spots),
        window: Window,
        limits: Limits,
        (necks, keep_off): (&Necks, &[Place]),
    ) -> bool {
        let is_cut = self.seeker.is_cut();
        // With a limit it is what a way costs that ends most searches, and that is quicker to find out as it is.
        if !is_cut || limits.most < f32::MAX || !to.pours.is_empty() {
            return is_cut;
        }
        self.within(n, &to.places, from, window, limits, (&[], necks, keep_off))
            .is_some()
            || self.seeker.is_cut()
    }

    /// A way on the whole board beside all others. Most that are looked for this far don't exist, as one end is in a
    /// pocket. So both ends are looked round in turn, further each time, until one of them shows it.
    fn on_whole_board(&mut self, n: usize, (from, to): (&Spots, &Spots), limits: Limits, has: Has) -> Option<Way> {
        let window = self.ground.grid.all();
        let mut most_work = POCKET;
        loop {
            let capped = Limits { most_work, ..limits };
            let way = self.within(n, &from.places, to, window, capped, has);
            if way.is_some() || !self.seeker.has_given_up {
                return way;
            }
            if self
                .within(n, &to.places, from, window, capped, (&[], has.1, has.2))
                .is_some()
            {
                return self.within(n, &from.places, to, window, limits, has);
            }
            if !self.seeker.has_given_up {
                return None;
            }
            most_work *= 4;
            if most_work > limits.most_work {
                return None;
            }
        }
    }

    /// What ways of a net cost, in steps.
    pub(in crate::many) fn price_of(&self, n: usize, ways: &[Way]) -> f32 {
        price_of(self.ground, self.prices, &self.traffic.bundles, n, ways)
    }

    pub(super) fn within(
        &mut self,
        n: usize,
        from: &[Place],
        to: &Spots,
        window: Window,
        limits: Limits,
        (ways, necks, keep_off): Has,
    ) -> Option<Way> {
        let ground = self.ground;
        let line = &ground.lines[n];
        let mut no_vias = ground.walls.own_vias[n].clone();
        let grid = &ground.grid;
        ways.iter()
            .flat_map(|way| way.vias(grid))
            .for_each(|(spot, _)| self.round_via(n, spot, &mut no_vias));
        for _ in 0..VIA_TRIES {
            let field = Field {
                grid,
                walls: &ground.walls,
                pours: &ground.pours,
                kept: &ground.kept,
                via_lines: &ground.via_lines,
                pitches: &ground.pitches,
                rows: &ground.rows,
                traffic: self.traffic,
                prices: self.prices,
                own: self.own,
            };
            let errand = Errand {
                line,
                necks,
                from,
                to,
                window,
                pressure: limits.pressure,
                most: limits.most,
                most_work: limits.most_work,
                is_careful: limits.is_careful,
                no_vias: &no_vias,
                near_pads: &ground.walls.near_pads[n],
                keep_off,
            };
            let way = self.seeker.find(&field, &errand)?;
            let vias: Vec<Place> = way.vias(grid).map(|(spot, _)| spot).collect();
            let close = self.too_close(n, &vias);
            if close.is_empty() {
                return Some(way);
            }
            close.into_iter().for_each(|spot| self.round_via(n, spot, &mut no_vias));
        }
        None
    }

    /// The places round one of its vias where a net cannot have another.
    fn round_via(&self, n: usize, spot: Place, places: &mut Vec<Place>) {
        let grid = &self.ground.grid;
        let (_, x, y) = grid.split(spot);
        let round = &self.beside[self.ground.lines[n].own.via];
        let near = round
            .iter()
            .map(|(dx, dy)| (x + dx, y + dy))
            .filter(|&(x, y)| grid.holds(x, y));
        // The spot itself is kept: going down there again makes no new hole.
        places.extend(near.filter(|&at| at != (x, y)).map(|(x, y)| grid.place(0, x, y)));
    }

    /// Those of a way's own vias that are too close to an earlier one.
    fn too_close(&self, n: usize, vias: &[Place]) -> Vec<Place> {
        let grid = &self.ground.grid;
        let round = &self.beside[self.ground.lines[n].own.via];
        let is_near = |a: Place, b: Place| {
            let ((_, ax, ay), (_, bx, by)) = (grid.split(a), grid.split(b));
            a != b && round.contains(&(ax - bx, ay - by))
        };
        let near = |(n, &spot): (usize, &Place)| vias[..n].iter().any(|&other| is_near(spot, other)).then_some(spot);
        vias.iter().enumerate().filter_map(near).collect()
    }
}

fn nearest(grid: &Grid, places: &[Place], goal: Window) -> Place {
    let middle = (goal.left + goal.right, goal.top + goal.bottom);
    let far = |place: &Place| {
        let (_, x, y) = grid.split(*place);
        i64::from(2 * x - middle.0).pow(2) + i64::from(2 * y - middle.1).pow(2)
    };
    places.iter().copied().min_by_key(far).unwrap_or_default()
}
