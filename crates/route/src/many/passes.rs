//! Routes, lays, fills the areas again, and goes on with what the new tracks have cut off from its area.
//!
//! The tracks of the passes before may still move, so that a pad that they have shut in gets out again. Only those of
//! nets with areas stay, as their areas are filled round them.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ecad_connect::{Connectivity, ItemId as Joined};
use ecad_model::{LayerId, NetId, Zone};
use ecad_rules::ItemId;

use super::ground::Ground;
use super::known::Known;
use super::narrow::necks;
use super::rounds::Net;
use super::shut::{self, ShutIn};
use super::task::named;
use super::tries::{self, Goes, Outcome};
use super::{Many, ManyOptions, OpenConnection, Watch, lay};
use crate::route::Laid;
use crate::world::World;

/// So often what is still open is looked at again.
const PASSES: usize = 8;
/// So many passes that don't help may follow each other.
const MOST_IN_VAIN: usize = 3;
/// So often a go is continued that left something open, before others are tried.
const AGAIN: usize = 3;

pub(super) fn route(world: &World, options: &ManyOptions, watch: &Watch) -> Option<Many> {
    let board = world.board();
    let nets = (1..board.nets.len() as u32)
        .map(NetId)
        .filter(|net| options.nets.is_empty() || options.nets.contains(net));
    let nets: Vec<NetId> = nets.collect();
    let mut many = Many::default();
    let mut now = Now::new(world, &many.laid, watch)?;
    let mut left = now.open(&nets);
    many.wanted = now.missing(&left);
    let mut pass = Pass {
        nets: &nets,
        layers: board.copper().filter(|layer| options.allows(*layer)).collect(),
        tries: options.tries,
        watch,
        base: now.clone(),
        fixed: Laid::default(),
        known: Known::default(),
        size: 0,
        work: AtomicU64::new(0),
    };
    let (mut shut_in, mut in_vain) = (Vec::new(), 0);
    for _ in 0..PASSES {
        if left.is_empty() || pass.layers.is_empty() || pass.is_spent() {
            break;
        }
        let Some((plan, best)) = pass.best() else { break };
        let (laid, wrong) = lay::lay(&pass.base.world, &plan.ground, &best.nets);
        let all = joined(&pass.fixed, &laid);
        let Some(next) = Now::new(world, &all, watch) else {
            break;
        };
        let still = next.open(&nets);
        // What has no way on the grid has none in the next pass either. That is for what the exact measure and the
        // areas make of it.
        let is_as_seen = next.missing(&still) == best.open + plan.left_out.0;
        // What the exact measure has thrown out has to go round what is there, so then nothing moves. Nor do nets with
        // areas, as these are filled round their tracks.
        let has_area = |net: NetId| board.zones.iter().any(|zone| zone.net == net);
        let moves = |net: NetId| wrong.is_empty() && !still.contains(&net) && !has_area(net);
        if next.missing(&still) < now.missing(&left) {
            shut_in = plan.left_out.1;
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
    many.work = pass.work.into_inner();
    many.necks = necks(world, &many.laid);
    many.open = left.iter().flat_map(|&net| now.open_on(net)).collect();
    for open in &mut many.open {
        let has = |pad: ItemId| open.from.iter().chain(&open.to).any(|&item| named(item) == Some(pad));
        open.shut_in = shut_in.iter().find(|shut| has(shut.pad)).cloned();
    }
    Some(many)
}

/// The task of a pass, and all nets after the first round.
pub(super) struct Plan {
    pub ground: Ground,
    pub start: Vec<Net>,
    /// How many connections have no way at all and are left out, and why.
    left_out: (usize, Vec<ShutIn>),
}

/// What a pass starts from.
struct Pass<'a> {
    nets: &'a [NetId],
    layers: Vec<LayerId>,
    tries: usize,
    watch: &'a Watch<'a>,
    base: Now,
    /// What the passes before have laid and this one leaves where it is.
    fixed: Laid,
    /// The rest of it, which may move.
    known: Known,
    /// How many places the largest first round took.
    size: u64,
    work: AtomicU64,
}

impl Pass<'_> {
    /// The best that can be found, and the plan that it is for.
    fn best(&mut self) -> Option<(Plan, Outcome)> {
        let mut cramped = BTreeSet::new();
        let mut plan = self.plan(&mut cramped, None)?;
        let mut done = vec![self.goes(&plan).first()?];
        for _ in 0..AGAIN {
            if done[0].open == 0 || self.is_spent() {
                break;
            }
            // Where only a few are open it is quicker to go on from what there is, with more freedom for those.
            let lines = plan.ground.lines.iter().zip(&done[0].nets);
            cramped.extend(
                lines
                    .filter(|(_, net)| !net.open.is_empty())
                    .map(|(line, _)| line.own.net),
            );
            let known = Known::new(&plan.ground, &done[0].nets, |_| true);
            let next = self.plan(&mut cramped, Some(&known))?;
            let again = self.goes(&next).first()?;
            if again.open >= done[0].open {
                break;
            }
            (plan, done) = (next, vec![again]);
        }
        if done[0].open > 0 && !self.is_spent() {
            done.extend(self.goes(&plan).others(self.tries));
        }
        let best = self.goes(&plan).best(done, &self.known)?;
        Some((plan, best))
    }

    fn is_spent(&self) -> bool {
        tries::work_left(&self.work) == 0
    }

    fn goes<'a>(&'a self, plan: &'a Plan) -> Goes<'a> {
        Goes {
            world: &self.base.world,
            plan,
            size: self.size,
            watch: self.watch,
            work: &self.work,
        }
    }

    /// The task, from the ways that are known. Nets that have no way at all may be narrow for longer, and are looked at
    /// again.
    fn plan(&mut self, cramped: &mut BTreeSet<NetId>, known: Option<&Known>) -> Option<Plan> {
        let world = &self.base.world;
        let open = self.base.open(self.nets);
        loop {
            let mut ground = Ground::new(world, &self.base.joined, &open, self.layers.clone(), cramped);
            let (mut start, work) = tries::start(world, &ground, known.unwrap_or(&self.known), self.watch)?;
            self.work.fetch_add(work, Ordering::Relaxed);
            self.size = self.size.max(work);
            let shut = ground.lines.iter().zip(&start).filter(|(_, net)| !net.open.is_empty());
            let before = cramped.len();
            cramped.extend(shut.map(|(line, _)| line.own.net));
            if cramped.len() == before {
                let left_out = shut::leave_out(world, &mut ground, &mut start);
                return Some(Plan {
                    ground,
                    start,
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

fn joined(fixed: &Laid, laid: &Laid) -> Laid {
    let mut all = fixed.clone();
    all.tracks.extend(laid.tracks.iter().cloned());
    all.vias.extend(laid.vias.iter().cloned());
    all
}

/// The board with what is laid so far, its areas filled again round that.
#[derive(Clone)]
struct Now {
    world: Arc<World>,
    joined: Connectivity,
}

impl Now {
    /// `None` when it was stopped.
    fn new(world: &World, laid: &Laid, watch: &Watch) -> Option<Self> {
        let mut world = lay::world_with(world, laid);
        let is_poured = |zone: &Arc<Zone>| zone.keepout.is_none() && !zone.teardrop;
        if world.board().zones.iter().any(is_poured) {
            let control = ecad_fill::Control {
                stop: watch.stop,
                progress: None,
            };
            let filled = ecad_fill::fill(world.rules().after(world.board()), &control)?;
            let mut board = world.board().clone();
            for (n, zone) in Arc::make_mut(&mut board.zones).iter_mut().enumerate() {
                Arc::make_mut(zone).fills = filled.fills(ecad_rules::ItemId::Zone(n as u32));
            }
            world = Arc::new(World::new(Arc::new(world.rules().after(&board))));
        }
        let joined = Connectivity::new(world.board());
        Some(Self { world, joined })
    }

    /// Those of the nets with connections left to make.
    fn open(&self, nets: &[NetId]) -> Vec<NetId> {
        self.joined.nets_to_route(nets.iter().copied())
    }

    fn missing(&self, nets: &[NetId]) -> usize {
        nets.iter().map(|&net| self.joined.missing_on(net)).sum()
    }

    /// What is not joined yet on a net: its pieces with pads, each with the largest.
    fn open_on(&self, net: NetId) -> Vec<OpenConnection> {
        let has_pad = |items: &Vec<Joined>| items.iter().any(|item| matches!(item, Joined::Pad { .. }));
        let mut pieces: Vec<Vec<Joined>> = self.joined.clusters(net).filter(has_pad).collect();
        pieces.sort_by_key(|items| std::cmp::Reverse(items.len()));
        let mut pieces = pieces.into_iter();
        let Some(from) = pieces.next() else { return Vec::new() };
        let to = pieces.map(|to| OpenConnection {
            net,
            from: from.clone(),
            to,
            shut_in: None,
        });
        to.collect()
    }
}
