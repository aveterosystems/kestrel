//! Routes, lays, fills the areas again, and goes on with what the new tracks have cut off from its area.
//!
//! The tracks of the passes before may still move, so that a pad that they have shut in gets out again. Only those of
//! nets with areas stay, as their areas are filled round them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use ecad_connect::Connectivity;
use ecad_model::{LayerId, NetId};
use ecad_rules::ItemId;

use crate::many::bargain::known::Known;
use crate::many::bargain::rounds::{Net, is_over};
use crate::many::bargain::tries::{self, Goes, Outcome};
use crate::many::board::ground::{Asked, Ground};
use crate::many::board::now::Now;
use crate::many::lay::exact as lay;
use crate::many::lay::showing::Showing;
use crate::many::nets::islands::{grounds_outside, without_spare};
use crate::many::nets::shut::{self, LeftOut};
use crate::many::nets::task::named;
use crate::many::widths::barrels;
use crate::many::widths::brushes::Freedom;
use crate::many::widths::necks::necks;
use crate::many::{Many, ManyOptions, Progress, Rough, Watch};
use crate::route::Laid;
use crate::world::World;

/// So often what is still open is looked at again.
const PASSES: usize = 8;
/// So many passes that don't help may follow each other.
const MOST_IN_VAIN: usize = 3;
/// So often a go is continued that left something open, before others are tried.
const AGAIN: usize = 3;
/// This part of the time is kept for making short and wide what was found. Otherwise the search for the last open
/// connection takes all of it, and the rest of the board looks as it did when that began.
const FOR_THE_END: u32 = 4;

pub(super) fn route(world: &World, options: &ManyOptions, watch: &Watch) -> Option<Many> {
    let board = world.board();
    let nets = nets_of(world, options);
    let mut many = Many::default();
    let mut now = Now::new(world, &many.laid, watch)?;
    let mut left = now.open(&nets);
    many.wanted = now.missing(&left);
    let mut pass = Pass::new(options, watch, (&now, &left), &nets);
    let (mut shut_in, mut in_vain) = (Vec::new(), 0);
    for n in 0..PASSES {
        // However little time there is, the first pass gives something.
        if left.is_empty() || pass.layers.is_empty() || n > 0 && pass.is_spent() {
            break;
        }
        let Some((plan, best)) = pass.best() else { break };
        watch.tell(Progress::Checking);
        let (laid, wrong) = lay::lay(&pass.base.world, &plan.ground, &best.nets);
        let all = joined(&pass.fixed, &laid);
        let Some(next) = Now::new(world, &all, watch) else {
            break;
        };
        let still = next.open(&nets);
        eprintln!(
            "ZZ PASS {n} {:?} missing {} was {} wrong {}",
            Instant::now(),
            next.missing(&still),
            now.missing(&left),
            wrong.len()
        );
        // What has no way on the grid has none in the next pass either. That is for what the exact measure and the
        // areas make of it, and for pieces that can only be joined to each other.
        let is_as_seen = !plan.left_out.may_join && next.missing(&still) == best.open + plan.left_out.count;
        // What the exact measure has thrown out has to go round what is there, so then nothing moves. Nor do nets with
        // areas, as these are filled round their tracks.
        let has_area = |net: NetId| board.zones.iter().any(|zone| zone.net == net);
        let moves = |net: NetId| wrong.is_empty() && !still.contains(&net) && !has_area(net);
        if next.missing(&still) < now.missing(&left) {
            shut_in = plan.left_out.why;
            pass.known = Known::new(&plan.ground, &best.nets, moves);
            pass.go_on(world, &next, &all);
            (many.laid, now, left) = (all, next, still);
            in_vain = 0;
            if is_as_seen {
                break;
            }
            continue;
        }
        if is_as_seen {
            break;
        }
        in_vain += 1;
        match in_vain {
            // It cut off as much from areas as it joined, and that may still get out.
            1..=MOST_IN_VAIN => {
                pass.known = Known::new(&plan.ground, &best.nets, moves);
                pass.go_on(world, &next, &all);
            }
            // Then only what has room beside the best so far is left to try.
            _ if in_vain == MOST_IN_VAIN + 1 => {
                pass.known = Known::default();
                pass.go_on(world, &now, &many.laid);
            }
            _ => break,
        }
    }
    if watch.is_stopped() && many.laid == Laid::default() {
        return None;
    }
    many.is_out_of_time = !left.is_empty() && is_over(pass.until);
    many.work = pass.work.into_inner();
    if let Some(without) = now.without_strays(world, &many.laid, watch) {
        (now, many.laid) = without;
    }
    if pass.is_cut
        && let Some(without) = without_spare(world, (&now, &many.laid), &pass.outside, watch)
    {
        (now, many.laid) = without;
    }
    many.few_vias = barrels::add(world, &mut now, &mut many.laid, (&options.trunks, watch));
    many.necks = necks(&now.world, &now.joined, &many.laid);
    many.open = left.iter().flat_map(|&net| now.open_on(net)).collect();
    for open in &mut many.open {
        let has = |pad: ItemId| open.from.iter().chain(&open.to).any(|&item| named(item) == Some(pad));
        open.shut_in = shut_in.iter().find(|shut| has(shut.pad)).cloned();
    }
    Some(many)
}

/// What a short go gives. It says which of two boards is easier to route, as those that are hard for a short go are hard
/// for a long one too. `None` when it was stopped.
pub(super) fn rough(world: &World, options: &ManyOptions, watch: &Watch) -> Option<Rough> {
    let nets = nets_of(world, options);
    let now = Now::new(world, &Laid::default(), watch)?;
    let left = now.open(&nets);
    if left.is_empty() {
        return Some(Rough::default());
    }
    let mut pass = Pass::new(options, watch, (&now, &left), &nets);
    if pass.layers.is_empty() {
        return Some(Rough {
            open: now.missing(&left),
            cost: 0,
        });
    }
    let plan = pass.plan(&mut BTreeMap::new(), None, None)?;
    let go = pass.goes(&plan).brief()?;
    Some(Rough {
        open: go.open + plan.left_out.count,
        cost: go.length(&plan.ground),
    })
}

fn nets_of(world: &World, options: &ManyOptions) -> Vec<NetId> {
    let all = (1..world.board().nets.len() as u32).map(NetId);
    all.filter(|net| options.nets.is_empty() || options.nets.contains(net))
        .collect()
}

/// The task of a pass, and all nets after the first round.
pub(super) struct Plan {
    pub ground: Ground,
    pub start: Vec<Net>,
    /// Those that are where they belong and stay there.
    pub stays: BTreeSet<usize>,
    /// What has no way at all.
    left_out: LeftOut,
}

/// What a pass starts from.
struct Pass<'a> {
    nets: &'a [NetId],
    asked: Asked<'a>,
    layers: Vec<LayerId>,
    tries: usize,
    watch: &'a Watch<'a>,
    /// When the time to look for ways is up, and when all of it is.
    until: Option<Instant>,
    end: Option<Instant>,
    base: Now,
    /// The grounds that tracks may cut apart.
    outside: BTreeSet<NetId>,
    /// Whether they did, so that these are routed as if they had no areas.
    is_cut: bool,
    /// What the passes before have laid and this one leaves where it is.
    fixed: Laid,
    /// The rest of it, which may move.
    known: Known,
    /// How many places the largest first round took.
    size: u64,
    work: AtomicU64,
}

impl<'a> Pass<'a> {
    /// The first one, on a board where some of the nets are `left` to join.
    fn new(options: &'a ManyOptions, watch: &'a Watch<'a>, (now, left): (&Now, &[NetId]), nets: &'a [NetId]) -> Self {
        let (board, began) = (now.world.board(), Instant::now());
        let has_tracks: BTreeSet<NetId> = board.tracks.iter().map(|track| track.net).collect();
        // Where most is routed already, ground pads that an area joins are left as they are.
        let is_new = left.len() > nets.iter().filter(|net| has_tracks.contains(net)).count();
        Self {
            nets,
            asked: Asked {
                passing: &options.passing,
                trunks: &options.trunks,
                groups: &options.groups,
            },
            layers: board.copper().filter(|layer| options.allows(*layer)).collect(),
            tries: options.tries,
            watch,
            until: options
                .time
                .and_then(|time| began.checked_add(time - time / FOR_THE_END)),
            end: options.time.and_then(|time| began.checked_add(time)),
            outside: grounds_outside(board)
                .into_iter()
                .filter(|net| is_new && nets.contains(net))
                .collect(),
            is_cut: false,
            base: if is_new { now.with_ground_beneath() } else { now.clone() },
            fixed: Laid::default(),
            known: Known::default(),
            size: 0,
            work: AtomicU64::new(0),
        }
    }
}

impl Pass<'_> {
    /// The best that can be found, and the plan that it is for.
    fn best(&mut self) -> Option<(Plan, Outcome)> {
        let mut freedom = BTreeMap::new();
        // However little time there is, the first plan is made whole, so that something comes of it.
        let until = self.until.filter(|_| self.work.load(Ordering::Relaxed) > 0);
        let mut plan = self.plan(&mut freedom, None, until)?;
        let mut done = vec![self.goes(&plan).first()?];
        let zz = |what: &str, one: &Outcome, plan: &Plan| {
            let open: Vec<_> = one
                .nets
                .iter()
                .zip(&plan.ground.lines)
                .filter(|(net, _)| !net.open.is_empty())
                .map(|(net, line)| {
                    (
                        self.base.world.board().nets[line.own.net.0 as usize].name.to_string(),
                        net.open.len(),
                    )
                })
                .collect();
            eprintln!(
                "ZZ GO {what} {:?} stays {} left out {} open {open:?}",
                Instant::now(),
                plan.stays.len(),
                plan.left_out.count
            );
        };
        zz("first", &done[0], &plan);
        if !self.is_cut && self.known.is_empty() && self.cuts_ground(&plan, &done[0]) {
            self.is_cut = true;
            self.base = self.base.without_areas(&self.outside, |_| true);
            freedom.clear();
            plan = self.plan(&mut freedom, None, None)?;
            done = vec![self.goes(&plan).first()?];
        }
        for _ in 0..AGAIN {
            if done[0].open == 0 || self.is_spent() {
                break;
            }
            // Where only a few are open it is quicker to go on from what there is, with more freedom for those.
            let has_more = give_more(&mut freedom, &plan.ground, &done[0].nets);
            let known = Known::new(&plan.ground, &done[0].nets, |_| true);
            let Some(next) = self.plan(&mut freedom, Some(&known), self.until) else {
                break;
            };
            let again = self.goes(&next).first()?;
            eprintln!(
                "ZZ GO again {:?} open {} was {}",
                Instant::now(),
                again.open,
                done[0].open
            );
            if again.open < done[0].open {
                (plan, done) = (next, vec![again]);
            } else if !has_more {
                break;
            }
        }
        if done[0].open > 0 && !self.is_spent() {
            let least = done[0].open;
            done.extend(self.goes(&plan).others(self.tries, least));
            eprintln!(
                "ZZ GO others {:?} {:?}",
                Instant::now(),
                done.iter().map(|one| one.open).collect::<Vec<_>>()
            );
        }
        let best = self.goes(&plan).best(done, &self.known)?;
        Some((plan, best))
    }

    /// Whether the areas of a ground join less once the tracks of a go are laid than the go takes them to.
    fn cuts_ground(&self, plan: &Plan, go: &Outcome) -> bool {
        if self.outside.is_empty() {
            return false;
        }
        let lines = plan.ground.lines.iter().zip(&go.nets);
        let own = lines.filter(|(line, _)| self.outside.contains(&line.own.net));
        let open = own.map(|(_, net)| net.open.len()).sum::<usize>() + plan.left_out.count;
        let (laid, _) = lay::lay(&self.base.world, &plan.ground, &go.nets);
        let now = Now::new(&self.base.world, &joined(&self.fixed, &laid), self.watch);
        let missing = |now: Now| {
            self.outside
                .iter()
                .map(|&net| now.joined.missing_on(net))
                .sum::<usize>()
        };
        now.is_some_and(|now| missing(now) > open)
    }

    fn is_spent(&self) -> bool {
        tries::work_left(&self.work) == 0 || is_over(self.until)
    }

    fn goes<'a>(&'a self, plan: &'a Plan) -> Goes<'a> {
        Goes {
            world: &self.base.world,
            plan,
            size: self.size,
            watch: self.watch,
            showing: self.showing(),
            work: &self.work,
            until: self.until,
            end: self.end,
        }
    }

    fn showing(&self) -> Option<Showing<'_>> {
        let (world, fixed) = (&*self.base.world, &self.fixed);
        self.watch.viewer.map(|viewer| Showing { viewer, world, fixed })
    }

    /// The task, from the ways that are known. Nets that have no way at all are looked at again with more freedom.
    /// `None` when it was stopped or the time was up.
    fn plan(
        &mut self,
        freedom: &mut BTreeMap<NetId, Freedom>,
        known: Option<&Known>,
        until: Option<Instant>,
    ) -> Option<Plan> {
        let world = &self.base.world;
        let open = self.base.open(self.nets);
        loop {
            let mut ground = Ground::new(
                world,
                &self.base.joined,
                &open,
                self.layers.clone(),
                self.asked,
                freedom,
            );
            let known = known.unwrap_or(&self.known);
            let (mut start, stays, work) = tries::start(world, &ground, known, (self.watch, self.showing()), until)?;
            self.work.fetch_add(work, Ordering::Relaxed);
            self.size = self.size.max(work);
            if !give_more(freedom, &ground, &start) {
                let left_out = shut::leave_out(world, &mut ground, &mut start);
                return Some(Plan {
                    ground,
                    start,
                    stays,
                    left_out,
                });
            }
        }
    }

    /// For the next pass: the board with what does not move, and its areas as they are round everything.
    fn go_on(&mut self, world: &World, now: &Now, laid: &Laid) {
        self.fixed = laid.clone();
        self.fixed.tracks.retain(|track| !self.known.has(track.net));
        self.fixed.vias.retain(|via| !self.known.has(via.net));
        let mut board = lay::world_with(world, &self.fixed).board().clone();
        board.zones = now.world.board().zones.clone();
        let world = Arc::new(World::new(Arc::new(world.rules().after(&board))));
        let joined = Connectivity::new(world.board());
        self.base = Now { world, joined };
    }
}

/// Lets the nets with open connections be narrow more freely. `false` when that would change nothing.
fn give_more(freedom: &mut BTreeMap<NetId, Freedom>, ground: &Ground, nets: &[Net]) -> bool {
    let mut has_more = false;
    for (line, _) in ground.lines.iter().zip(nets).filter(|(_, net)| !net.open.is_empty()) {
        let own = freedom.entry(line.own.net).or_default();
        if *own == Freedom::Near || line.own.longest.is_some() {
            *own = own.next();
            has_more = true;
        }
    }
    has_more
}

pub(super) fn joined(fixed: &Laid, laid: &Laid) -> Laid {
    let mut all = fixed.clone();
    all.tracks.extend(laid.tracks.iter().cloned());
    all.vias.extend(laid.vias.iter().cloned());
    all
}
