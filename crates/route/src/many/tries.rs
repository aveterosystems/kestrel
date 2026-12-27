//! Goes at the same task with different prices: one, and several at once where that isn't enough. The best counts.

use std::ops::Range;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use ecad_model::{CopperUse, LayerKind};

use super::ground::Ground;
use super::prices::Prices;
use super::rounds::{Net, Try};
use super::{Progress, Watch};
use crate::world::World;

/// What a via costs, in steps, and how many times more a step on a layer with a large area costs.
const PRICES: [(f32, f32); 12] = [
    (12.0, 2.5),
    (24.0, 1.5),
    (8.0, 2.5),
    (40.0, 1.5),
    (16.0, 1.5),
    (30.0, 2.5),
    (10.0, 1.5),
    (60.0, 1.5),
    (6.0, 2.5),
    (20.0, 4.0),
    (14.0, 1.0),
    (8.0, 1.0),
];
/// What a via is worth in track when results are compared, in steps.
const VIA_WORTH: f32 = 40.0;
/// Once one has joined everything, those beside it may look at so many times as many places as it did.
const MORE_WORK: u64 = 3;
/// The memory that all of them may take together.
const MOST_MEMORY: usize = 6 << 30;

/// So many of the best are made shorter.
const FINALISTS: usize = 3;

/// What came out of one.
struct Outcome {
    nets: Vec<Net>,
    open: usize,
    price: f32,
}

/// The nets of the best of at most `count` goes, always the same for the same board, and how many places were looked
/// at. `None` when it was stopped before one was done.
pub(super) fn best(world: &World, ground: &Ground, count: usize, watch: &Watch) -> Option<(Vec<Net>, u64)> {
    // Where the first joins everything, others hardly ever find anything better, and take as long again each.
    let (mut done, mut work) = goes(world, ground, 0..1, watch);
    if done.iter().all(|outcome| outcome.open > 0) {
        let (others, more) = goes(world, ground, 1..count.min(PRICES.len()), watch);
        done.extend(others);
        work += more;
    }
    done.sort_by(by_worth);
    done.truncate(FINALISTS);
    watch.tell(Progress::Shortening);
    let shorter = AtomicU64::new(0);
    let mut finals = each(ground, 0..done.len(), |n| {
        let mut one = Try::new(ground, prices_of(world, ground, (VIA_WORTH, 1.5)));
        one.go_back_to(done[n].nets.clone());
        // What is stopped half way is still better than before.
        one.shorten(watch);
        shorter.fetch_add(one.work(), Ordering::Relaxed);
        Some(outcome(one, world))
    });
    finals.sort_by(by_worth);
    let best = finals.into_iter().next()?;
    Some((best.nets, work + shorter.into_inner()))
}

/// What comes out with some of the prices, and how many places were looked at.
fn goes(world: &World, ground: &Ground, which: Range<usize>, watch: &Watch) -> (Vec<Outcome>, u64) {
    let (least_work, all_work) = (AtomicU64::new(u64::MAX), AtomicU64::new(0));
    let limit = || least_work.load(Ordering::Relaxed).saturating_mul(MORE_WORK);
    // One of them stands for all in what is told.
    let first = which.start;
    let mut done = each(ground, which, |n| {
        let mut one = Try::new(ground, prices_of(world, ground, PRICES[n]));
        let watch = Watch {
            progress: watch.progress.filter(|_| n == first),
            ..*watch
        };
        let is_done = one.run(&watch, &limit) && one.settle(&watch);
        let work = one.work();
        all_work.fetch_add(work, Ordering::Relaxed);
        if !is_done {
            return None;
        }
        if one.open() == 0 {
            least_work.fetch_min(work, Ordering::Relaxed);
        }
        Some((work, outcome(one, world)))
    });
    // Which of them were still at work when the first was done hangs on the machine, so those above the limit never
    // count.
    let limit = limit();
    done.retain(|(work, _)| *work <= limit);
    let done = done.into_iter().map(|(_, outcome)| outcome);
    (done.collect(), all_work.into_inner())
}

fn outcome(mut one: Try, world: &World) -> Outcome {
    one.prices = prices_of(world, one.ground, (VIA_WORTH, 1.0));
    Outcome {
        open: one.open(),
        price: one.price(),
        nets: one.nets,
    }
}

fn by_worth(a: &Outcome, b: &Outcome) -> std::cmp::Ordering {
    a.open.cmp(&b.open).then(a.price.total_cmp(&b.price))
}

/// What `work` gives for each number, in that order, as many at once as the cores and the memory allow.
fn each<T: Send>(ground: &Ground, numbers: Range<usize>, work: impl Fn(usize) -> Option<T> + Sync) -> Vec<T> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let at_once = (MOST_MEMORY / memory(ground).max(1)).clamp(1, cores.min(numbers.len()).max(1));
    let (next, done) = (AtomicUsize::new(numbers.start), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..at_once {
            scope.spawn(|| {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    if n >= numbers.end {
                        return;
                    }
                    if let (Some(one), Ok(mut done)) = (work(n), done.lock()) {
                        done.push((n, one));
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_by_key(|(n, _)| *n);
    done.into_iter().map(|(_, one)| one).collect()
}

/// About what one go needs, in bytes.
fn memory(ground: &Ground) -> usize {
    let (all, sheet) = (ground.grid.len(), ground.grid.sheet());
    let brushes = &ground.brushes;
    let states = if brushes.of.iter().any(|own| own.narrow.is_some()) {
        2
    } else {
        1
    };
    all * (states * 9 + 16 + 2 * brushes.tracks.len()) + sheet * (4 + 2 * brushes.vias.len())
}

fn prices_of(world: &World, ground: &Ground, (via, on_area): (f32, f32)) -> Prices {
    let board = world.board();
    let price = |&layer: &ecad_model::LayerId| {
        let is_power = matches!(
            board.layers.get(layer.0 as usize).map(|l| l.kind),
            Some(LayerKind::Copper(CopperUse::Power))
        );
        let has_area = board
            .zones
            .iter()
            .any(|zone| zone.keepout.is_none() && !zone.teardrop && zone.layers.contains(layer));
        if is_power || has_area { on_area } else { 1.0 }
    };
    Prices {
        via,
        layers: ground.grid.layers.iter().map(price).collect(),
        turn: 0.3,
        narrow: 2.0,
        change: 6.0,
    }
}
