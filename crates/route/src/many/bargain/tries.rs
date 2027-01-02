//! Goes at the same task with different prices: one, and several at once where that isn't enough. The best counts.

use std::collections::BTreeSet;
use std::f32::consts::SQRT_2;
use std::ops::Range;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

use ecad_connect::grounds_on;
use ecad_model::{LayerId, Nm};

use crate::many::bargain::batches::BATCH;
use crate::many::bargain::known::Known;
use crate::many::bargain::rounds::{Most, Net, Try, is_over};
use crate::many::board::ground::Ground;
use crate::many::board::whole;
use crate::many::lay::showing::Showing;
use crate::many::nets::leaving::ASKEW;
use crate::many::passes::Plan;
use crate::many::search::prices::{Prices, SLANT};
use crate::many::search::seek::Seeker;
use crate::many::{Progress, Watch};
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
/// What a via is worth in track when results are compared and made shorter. One through a board of 1.6 mm has 1.3 nH
/// (Johnson and Graham, *High-Speed Digital Design*, 1993, chapter 7), and so have about 2 mm of a thin track over a
/// plane on the far side.
const VIA_WORTH: Nm = 2_000_000;
/// How many times more a step costs on a layer that is kept whole. A track there cuts the way back of every signal
/// beside it, so it is the last resort, and then as short as can be.
const ON_WHOLE: f32 = 10.0;
/// The same on an outer layer for the ground that it is for, whose track there is no more than a piece of its area.
const ON_OWN: f32 = 0.1;
/// What a turn by 45 degrees costs, in steps: while nets bargain for places, and when results are compared and made
/// shorter. With the higher one from the start there are too many ways to look at, and large boards don't get done.
pub(in crate::many) const TURN: (f32, f32) = (1.0, 10.0);
/// So many are tried at once with other prices, and more only while that leaves less open. On 32 boards on which the
/// first go got stuck none of the eleven others ever got further.
const AT_ONCE: usize = 4;
/// Once one has joined everything, those beside it may look at so many times as many places as it did.
const MORE_WORK: u64 = 3;
/// The memory that all of them may take together.
const MOST_MEMORY: usize = 6 << 30;

/// So many of the best are made shorter.
const FINALISTS: usize = 3;

/// So many times as many places as in the first round of a board may the first go look at, each of the others, and
/// what makes the best of them shorter. Then the best so far counts.
const FIRST: u64 = 300;
const OTHERS: u64 = 100;
const SHORTER: u64 = 100;
/// More than so many places none of them looks at, however large the board. On crowded boards with 100 to 200 nets the
/// rounds take 450 to 720 million until next to nothing meets any more.
const MOST_WORK: u64 = 750_000_000;
/// After so many places a short go is over. See `docs/PLACEMENT.md` for how well it tells layouts apart.
const BRIEF: u64 = 75_000_000;
/// Once so many places were looked at in all, no new go begins. That is some minutes on a large board, and small ones
/// never come near it.
const MOST_IN_ALL: u64 = 2_000_000_000;

/// What came out of one.
pub(in crate::many) struct Outcome {
    pub nets: Vec<Net>,
    pub open: usize,
    price: f32,
}

impl Outcome {
    /// What it costs, as a length of track.
    pub fn length(&self, ground: &Ground) -> Nm {
        (f64::from(self.price) * ground.grid.step as f64) as Nm
    }
}

/// The nets after the first round of the first go, and how many places were looked at. As nothing but what is on the
/// board already keeps a net out then, what is open has no way at all. `None` when it was stopped or the time was up.
pub(in crate::many) fn start(
    world: &World,
    ground: &Ground,
    known: &Known,
    (watch, showing): (&Watch, Option<Showing>),
    until: Option<Instant>,
) -> Option<(Vec<Net>, BTreeSet<usize>, u64)> {
    let mut one = Try::new(
        ground,
        prices_of(world, ground, PRICES[0], ON_WHOLE),
        Most { until, ..Most::ANY },
    );
    one.showing = showing;
    if !one.start(known, watch) {
        return None;
    }
    let trunks = (0..ground.lines.len()).filter(|&n| ground.trunks.has(ground.lines[n].own.net));
    // Those that have their run keep it, as another go would lay them the shortest way.
    let (have_run, others): (Vec<usize>, Vec<usize>) = trunks.partition(|&n| known.of(ground, n).is_some());
    if known.is_empty() || known.is_rough && !others.is_empty() {
        one.settle_supplies(world);
    } else {
        one.stays = have_run.into_iter().collect();
    }
    Some((one.nets.clone(), std::mem::take(&mut one.stays), one.work()))
}

/// All goes at one plan.
pub(in crate::many) struct Goes<'a> {
    pub world: &'a World,
    pub plan: &'a Plan,
    /// How many places the first round of the board took, which is what its size is measured by.
    pub size: u64,
    pub watch: &'a Watch<'a>,
    pub showing: Option<Showing<'a>>,
    /// How many places all of them looked at.
    pub work: &'a AtomicU64,
    /// When the time to look for ways is up, and when all of it is.
    pub until: Option<Instant>,
    pub end: Option<Instant>,
}

impl Goes<'_> {
    /// Where this one joins everything, others hardly ever find anything better, and take as long again each. `None`
    /// when it was stopped.
    pub fn first(&self) -> Option<Outcome> {
        self.some(0..1, self.at_most(FIRST)).pop()
    }

    /// The first cut short, for no more than how many connections it leaves open.
    pub fn brief(&self) -> Option<Outcome> {
        let mut most = self.at_most(FIRST);
        most.work = most.work.min(BRIEF);
        self.some(0..1, most).pop()
    }

    /// Those with other prices, up to `count` with the first, until one joins everything or so many at once leave no
    /// less open than the `least` before them. What comes out is always the same for the same board.
    pub fn others(&self, count: usize, mut least: usize) -> Vec<Outcome> {
        let count = count.min(PRICES.len());
        let mut done = Vec::new();
        for first in (1..count).step_by(AT_ONCE) {
            let mut most = self.at_most(OTHERS);
            most.work = most.work.min(work_left(self.work) / AT_ONCE as u64);
            if most.work == 0 || is_over(self.until) {
                break;
            }
            done.extend(self.some(first..count.min(first + AT_ONCE), most));
            let now = done.iter().map(|one: &Outcome| one.open).min().unwrap_or(least);
            if now == 0 || now >= least {
                break;
            }
            least = now;
        }
        done
    }

    /// The best of them, once the few best are made shorter. Nets with the ways that they had before are as short as
    /// they get, unless something near them changes.
    pub fn best(&self, mut done: Vec<Outcome>, known: &Known) -> Option<Outcome> {
        let ground = &self.plan.ground;
        done.sort_by(by_worth);
        done.truncate(FINALISTS);
        self.watch.tell(Progress::Shortening);
        let mut finals = each(ground, 0..done.len(), |n| {
            let prices = last_prices(self.world, ground, 1.5);
            let most = Most {
                until: self.end,
                ..self.at_most(SHORTER)
            };
            let mut one = Try::new(ground, prices, most);
            one.showing = self.showing.filter(|_| n == 0);
            one.go_back_to(done[n].nets.clone());
            one.stays = self.plan.stays.clone();
            let is_new = |n: &usize| known.of(ground, *n) != Some(&one.nets[*n].ways);
            let new: BTreeSet<usize> = (0..one.nets.len()).filter(is_new).collect();
            // What is stopped half way is still better than before.
            one.shorten(new, self.watch);
            one.gather(self.watch);
            self.work.fetch_add(one.work(), Ordering::Relaxed);
            Some(outcome(one, self.world))
        });
        finals.sort_by(by_worth);
        finals.into_iter().next()
    }

    fn at_most(&self, times: u64) -> Most {
        Most {
            work: self.size.saturating_mul(times).min(MOST_WORK),
            until: self.until,
        }
    }

    /// What comes out with some of the prices, when each may do so much.
    fn some(&self, which: Range<usize>, most: Most) -> Vec<Outcome> {
        let ground = &self.plan.ground;
        let least_work = AtomicU64::new(u64::MAX);
        let limit = || least_work.load(Ordering::Relaxed).saturating_mul(MORE_WORK);
        // The goes share the cores and the memory.
        let at_once = searches_at_once(ground, which.len());
        // One of them stands for all in what is told.
        let first = which.start;
        let done = each(ground, which, |n| {
            // The others are only for what the first left open, so they may use more of it.
            let on_whole = if n == 0 { ON_WHOLE } else { PRICES[n].1 };
            let prices = prices_of(self.world, ground, PRICES[n], on_whole);
            let mut one = Try::new(ground, prices, most);
            one.at_once = at_once;
            // The others begin with nothing again, which looks like a step back.
            one.showing = self.showing.filter(|_| n == 0);
            let watch = Watch {
                progress: self.watch.progress.filter(|_| n == first),
                ..*self.watch
            };
            let has_started = if n == 0 {
                one.go_back_to(self.plan.start.clone());
                one.stays = self.plan.stays.clone();
                true
            } else {
                one.start(&Known::default(), &watch)
            };
            let is_done = has_started && one.run(&watch, &limit) && one.settle(&watch);
            let work = one.work();
            if is_done && one.open() == 0 {
                least_work.fetch_min(work, Ordering::Relaxed);
            }
            Some((work, is_done.then(|| outcome(one, self.world))))
        });
        // Which of them were still at work when the first was done hangs on the machine, so those above the limit
        // never count, and their work only up to there.
        let limit = limit();
        let work = done.iter().map(|(work, _)| work.min(&limit)).sum();
        self.work.fetch_add(work, Ordering::Relaxed);
        let in_time = done.into_iter().filter(|(work, _)| *work <= limit);
        in_time.filter_map(|(_, outcome)| outcome).collect()
    }
}
fn outcome(mut one: Try, world: &World) -> Outcome {
    one.prices = last_prices(world, one.ground, 1.0);
    Outcome {
        open: one.open(),
        price: one.price(),
        nets: one.nets,
    }
}

/// What results are compared and made shorter by.
fn last_prices(world: &World, ground: &Ground, on_area: f32) -> Prices {
    Prices {
        turn: TURN.1,
        slant: SLANT,
        askew: ASKEW,
        is_wide_later: false,
        ..prices_of(world, ground, (via_worth(ground), on_area), ON_WHOLE)
    }
}

/// How many places may still be looked at.
pub(in crate::many) fn work_left(work: &AtomicU64) -> u64 {
    MOST_IN_ALL.saturating_sub(work.load(Ordering::Relaxed))
}

fn via_worth(ground: &Ground) -> f32 {
    VIA_WORTH as f32 / ground.grid.step as f32
}

fn by_worth(a: &Outcome, b: &Outcome) -> std::cmp::Ordering {
    a.open.cmp(&b.open).then(a.price.total_cmp(&b.price))
}

/// What `work` gives for each number, in that order, as many at once as the cores and the memory allow.
fn each<T: Send>(ground: &Ground, numbers: Range<usize>, work: impl Fn(usize) -> Option<T> + Sync) -> Vec<T> {
    let at_once = most_at_once(ground).min(numbers.len());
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

/// How many searches the cores and the memory allow at once.
fn most_at_once(ground: &Ground) -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    (MOST_MEMORY / memory(ground).max(1)).clamp(1, cores.max(1))
}

/// The same for the searches of each of some goes, which share all but their own memory.
fn searches_at_once(ground: &Ground, goes: usize) -> usize {
    let (cores, goes) = (std::thread::available_parallelism().map_or(1, usize::from), goes.max(1));
    let for_others = (MOST_MEMORY / goes).saturating_sub(memory(ground));
    let searches = 1 + for_others / memory_of_search(ground).max(1);
    searches.clamp(1, (cores / goes).clamp(1, BATCH))
}

/// About what one go needs, in bytes.
fn memory(ground: &Ground) -> usize {
    let (all, sheet, brushes) = (ground.grid.len(), ground.grid.sheet(), &ground.brushes);
    memory_of_search(ground) + all * (4 + 2 * brushes.tracks.len()) + 2 * sheet * brushes.vias.len()
}

/// And what one search needs of that.
fn memory_of_search(ground: &Ground) -> usize {
    let has_narrow = ground.brushes.of.iter().any(|own| own.narrow.is_some());
    Seeker::memory(&ground.grid, has_narrow)
}

/// `on_whole` is how many times more a step costs on a layer that is kept whole.
pub(in crate::many) fn prices_of(world: &World, ground: &Ground, (via, on_area): (f32, f32), on_whole: f32) -> Prices {
    let (board, grid) = (world.board(), &ground.grid);
    let whole = whole::layers(board, grid);
    let price = |&layer: &LayerId| match () {
        () if whole::is_marked(board, layer) => ON_WHOLE,
        () if whole.contains(&layer) => on_whole,
        () if whole::has_plane(board, grid, layer) => on_area,
        () => 1.0,
    };
    let own_price = |layer: &LayerId| match whole.contains(layer) && whole::is_outside(board, *layer) {
        true => ON_OWN,
        false => price(layer),
    };
    let layers: Vec<f32> = grid.layers.iter().map(price).collect();
    Prices {
        via,
        trunks: ground.trunks.prices(board, grid, &layers),
        layers,
        grounds: (grounds_on(board, &whole), grid.layers.iter().map(own_price).collect()),
        turn: TURN.0,
        slant: if ground.is_plain { SQRT_2 } else { SLANT },
        askew: 1.0,
        narrow: 2.0,
        is_wide_later: true,
        change: 6.0,
        near_pad: via / 2.0,
    }
}
