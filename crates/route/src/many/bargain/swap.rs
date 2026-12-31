//! Nets change places where that is shorter for all of them together. Laid beside the others, a net goes round whatever
//! came first, however short the way through would be and however easily that could be somewhere else.

use std::collections::{BTreeSet, VecDeque};

use ecad_model::Nm;

use crate::many::Watch;
use crate::many::bargain::rounds::{Net, Try};
use crate::many::search::join::Limits;
use crate::many::search::way::Way;

/// How much more a place costs where another net is. A via in the way then counts as much as going some millimetres
/// round it, which is about what it costs to have it somewhere else.
const THROUGH: f32 = 5.0;
/// So many nets may be put through others in turn, each because the one before has left it open.
const CHAIN: usize = 4;
/// A supply that was laid first keeps its run. What joins a pad to it may move, if it is no longer than this.
const SPUR: Nm = 3_000_000;

impl Try<'_> {
    /// Puts each net through what it goes round, and has that go somewhere else. Those that have changed.
    pub fn change_places(&mut self, watch: &Watch) -> BTreeSet<usize> {
        let mut changed = BTreeSet::new();
        for n in 0..self.nets.len() {
            if watch.is_stopped() || self.is_spent() {
                break;
            }
            if self.stays.contains(&n) || !self.nets[n].open.is_empty() || self.nets[n].ways.is_empty() {
                continue;
            }
            let before = self.nets.clone();
            if self.push_through(n, &before) {
                let is_new = |n: &usize| self.nets[*n].ways != before[*n].ways;
                changed.extend((0..self.nets.len()).filter(is_new));
                self.show();
            }
        }
        changed
    }

    /// Whether this one through the others makes everything cheaper, and leaves no more open.
    fn push_through(&mut self, n: usize, before: &[Net]) -> bool {
        let limits = Limits {
            pressure: Some(THROUGH),
            ..self.less_than(n, &before[n])
        };
        let own = &self.ground.lines[n].own;
        self.traffic.remove(own, &before[n].ways);
        let net = self.search().whole(n, limits);
        self.traffic.add(own, &before[n].ways);
        if !net.open.is_empty() || net.ways == before[n].ways {
            return false;
        }
        let (open, price) = (self.open(), self.price());
        self.set(n, net);
        let mut todo = VecDeque::new();
        self.make_way(n, &mut todo);
        self.put_chain_through(&mut todo, CHAIN);
        self.traffic.history.fill(0.0);
        let is_better = self.open() <= open
            && self.price() < price
            && self.meetings().is_empty()
            && self.stays.iter().all(|&stay| self.keeps_its_run(stay, &before[stay]));
        if !is_better {
            self.go_back_to(before.to_vec());
        }
        is_better
    }

    /// Whether a supply has lost no more than what joins single pads to its run.
    fn keeps_its_run(&self, n: usize, before: &Net) -> bool {
        let most = (SPUR / self.ground.grid.step) as usize;
        let is_spur = |way: &&Way| way.0.len() <= most;
        let lost = before.ways.iter().filter(|way| !self.nets[n].ways.contains(way));
        self.nets[n].open.len() <= before.open.len() && lost.into_iter().all(|way| is_spur(&way))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{DesignSettings, LayerId, NetId};
    use ecad_rules::Rules;
    use ecad_rules::shape::Strokes;

    use super::*;
    use crate::many::Laid;
    use crate::many::bargain::rounds::Most;
    use crate::many::bargain::tries::prices_of;
    use crate::many::board::ground::Ground;
    use crate::many::board::now::Now;
    use crate::sketch;
    use crate::world::World;

    /// On one layer the first net joins two pads above and below the long second one, which came first.
    fn crossed(check: impl FnOnce(&mut Try)) {
        let mut board = sketch::board(1, 2);
        let pads = [(1, (0.0, -2.0)), (1, (0.0, 2.0)), (2, (-20.0, 0.0)), (2, (20.0, 0.0))];
        let pads = pads.map(|(net, at)| sketch::pad(net, at)).to_vec();
        board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads))]);
        let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Strokes::default());
        let world = Arc::new(World::new(Arc::new(rules)));
        let now = Now::new(&world, &Laid::default(), &Watch::default()).unwrap();
        let ground = Ground::new(
            &world,
            &now.joined,
            &[NetId(1), NetId(2)],
            vec![LayerId(0)],
            Default::default(),
            &Default::default(),
        );
        let mut one = Try::new(&ground, prices_of(&world, &ground, (12.0, 1.0), 1.0), Most::ANY);
        for n in [1, 0] {
            let net = one.search().whole(n, Limits::default());
            one.set(n, net);
        }
        assert_eq!(one.open(), 0);
        check(&mut one);
    }

    #[test]
    fn a_short_net_goes_straight_through_a_long_one_that_came_first() {
        crossed(|one| {
            let before = one.price();
            one.shorten([0, 1].into(), &Watch::default());
            assert!(one.price() > 0.9 * before, "each by itself is stuck");
            assert_eq!(one.change_places(&Watch::default()), [0, 1].into());
            assert!(one.price() < 0.7 * before, "{} of {before}", one.price());
            assert!(one.open() == 0 && one.meetings().is_empty());
            // Once is enough.
            assert!(one.change_places(&Watch::default()).is_empty());
        });
    }

    #[test]
    fn a_supply_that_was_laid_first_keeps_its_run() {
        crossed(|one| {
            one.stays = [1].into();
            assert!(one.change_places(&Watch::default()).is_empty());
        });
    }
}
