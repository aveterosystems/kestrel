//! Lays the ways that meet others again, several nets at a time.
//!
//! Each of a batch is looked for as if only it moved, and they are put on the grid one after the other. One that finds
//! another of its batch in its new way is looked for again in the next. So it settles as it would one by one, and what
//! comes out is the same however many cores there are.

use std::collections::VecDeque;
use std::iter::once;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::many::Watch;
use crate::many::bargain::rounds::{Net, Try};
use crate::many::board::reach::Marks;
use crate::many::search::join::{Limits, Search};
use crate::many::search::seek::Seeker;
use crate::many::search::way::Way;

/// So many nets are looked for at a time.
pub(in crate::many) const BATCH: usize = 8;

/// A net as it was found, and how many others are in its way.
struct Found {
    n: usize,
    net: Net,
    met: u64,
}

impl Try<'_> {
    /// Lays the ways of some nets again that are too close to others. `false` when it was stopped, also by having looked
    /// at more than `most_work`.
    pub fn lay_clashes_again(
        &mut self,
        todo: Vec<usize>,
        pressure: f32,
        watch: &Watch,
        most_work: &dyn Fn() -> u64,
    ) -> bool {
        let mut todo = VecDeque::from(todo);
        while !todo.is_empty() {
            if watch.is_stopped() || self.work() > most_work() {
                return false;
            }
            if self.is_spent() {
                break;
            }
            let mut batch = Vec::new();
            while batch.len() < BATCH
                && let Some(n) = todo.pop_front()
            {
                batch.extend(self.to_lay_again(n));
            }
            let again: Vec<usize> = self
                .find_all(&batch, pressure)
                .into_iter()
                .filter_map(|found| self.take(found))
                .collect();
            again.into_iter().rev().for_each(|n| todo.push_front(n));
            self.show();
        }
        true
    }

    /// A net with the ways that can stay. `None` when all is well with it.
    fn to_lay_again(&self, n: usize) -> Option<(usize, Vec<Way>)> {
        if self.stays.contains(&n) {
            return None;
        }
        let (line, net) = (&self.ground.lines[n], &self.nets[n]);
        let is_well = |way: &&Way| self.traffic.clashes(&line.own, way, 1).next().is_none();
        let ways: Vec<Way> = net.ways.iter().filter(is_well).cloned().collect();
        let is_bare = ways.is_empty() && line.pieces.len() > 1;
        (ways.len() < net.ways.len() || !net.open.is_empty() || is_bare).then_some((n, ways))
    }

    /// Looks for all nets of a batch at once, and gives them in the same order.
    fn find_all(&mut self, batch: &[(usize, Vec<Way>)], pressure: f32) -> Vec<Found> {
        let has_narrow = self.ground.lines.iter().any(|line| line.own.narrow.is_some());
        while self.others.len() + 1 < self.at_once.min(batch.len()) {
            let seeker = Seeker::new(&self.ground.grid, has_narrow);
            self.others.push((seeker, Marks::default()));
        }
        let (ground, prices, traffic) = (self.ground, &self.prices, &self.traffic);
        let (beside, nets) = (&self.beside[..], &self.nets);
        let limits = Limits {
            pressure: Some(pressure),
            ..Limits::default()
        };
        let (next, done) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
        let others = self.others.iter_mut().map(|(seeker, marks)| (seeker, marks));
        std::thread::scope(|scope| {
            for (seeker, marks) in once((&mut self.seeker, &mut self.marks)).chain(others) {
                scope.spawn(|| {
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some((n, ways)) = batch.get(at) else { return };
                        let own = &ground.lines[*n].own;
                        traffic.mark_own(own, &nets[*n].ways, marks);
                        let mut search = Search {
                            ground,
                            prices,
                            traffic,
                            beside,
                            seeker,
                            own: Some(marks),
                        };
                        let net = search.repaired(*n, ways.clone(), limits);
                        let met = traffic.met(own, &net.ways, Some(marks));
                        if let Ok(mut done) = done.lock() {
                            done.push((at, Found { n: *n, net, met }));
                        }
                    }
                });
            }
        });
        let mut done = done.into_inner().unwrap_or_default();
        done.sort_by_key(|(at, _)| *at);
        done.into_iter().map(|(_, found)| found).collect()
    }

    /// Puts a net on the grid as it was found. If one before it is in its way now, it stays as it was and is given back.
    fn take(&mut self, Found { n, net, met }: Found) -> Option<usize> {
        let own = &self.ground.lines[n].own;
        self.traffic.change(own, &self.nets[n].ways, &net.ways);
        if self.traffic.met(own, &net.ways, None) > met {
            self.traffic.change(own, &net.ways, &self.nets[n].ways);
            return Some(n);
        }
        self.nets[n] = net;
        None
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{DesignSettings, LayerId, NetId};
    use ecad_rules::Rules;
    use ecad_rules::shape::Strokes;

    use super::*;
    use crate::many::bargain::known::Known;
    use crate::many::bargain::rounds::Most;
    use crate::many::bargain::tries;
    use crate::many::board::ground::Ground;
    use crate::many::board::now::Now;
    use crate::many::board::traffic::Traffic;
    use crate::many::{Laid, World};
    use crate::sketch;

    #[test]
    fn what_comes_out_is_the_same_however_many_look_at_once() {
        // Nets from left to right, in the opposite order on the right, so that each has to cross all others.
        let count = 12;
        let mut board = sketch::board(2, count);
        let pads = (0..count).flat_map(|n| {
            let y = f64::from(n);
            [
                sketch::pad(n + 1, (0.0, y)),
                sketch::pad(n + 1, (15.0, f64::from(count - 1) - y)),
            ]
        });
        board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads.collect()))]);
        let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Strokes::default());
        let world = Arc::new(World::new(Arc::new(rules)));
        let watch = Watch::default();
        let now = Now::new(&world, &Laid::default(), &watch).unwrap();
        let nets: Vec<NetId> = (1..=count).map(NetId).collect();
        let layers = vec![LayerId(0), LayerId(1)];
        let ground = Ground::new(
            &world,
            &now.joined,
            &nets,
            layers,
            Default::default(),
            &Default::default(),
        );
        let laid = [1, 3, BATCH].map(|at_once| {
            let prices = tries::prices_of(&world, &ground, (12.0, 2.5), 10.0);
            let mut one = Try::new(&ground, prices, Most::ANY);
            one.at_once = at_once;
            assert!(one.start(&Known::default(), &watch));
            assert!(!one.meetings().is_empty(), "nothing to lay again");
            assert!(one.run(&watch, &|| u64::MAX));
            assert!(one.meetings().is_empty() && one.open() == 0);
            // What is on the grid is the ways as they are, and nothing of those before them.
            let mut anew = Traffic::new(ground.grid.clone(), ground.reaches.clone());
            for (line, net) in ground.lines.iter().zip(&one.nets) {
                anew.add(&line.own, &net.ways);
            }
            assert!(anew.on_track(0) == one.traffic.on_track(0) && anew.on_via(0) == one.traffic.on_via(0));
            let ways: Vec<Vec<Way>> = one.nets.iter().map(|net| net.ways.clone()).collect();
            (ways, one.work())
        });
        assert!(laid[0] == laid[1] && laid[0] == laid[2]);
    }
}
