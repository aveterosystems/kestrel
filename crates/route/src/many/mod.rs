//! Routes several nets together: the ones that are chosen, or all that are open.
//!
//! All nets are laid on a grid as if others were hardly there, and then again and again while places that several of
//! them want get dearer, until none meets another. What still does is taken out, joined again round everything else,
//! and made shorter. Where that leaves something open, several goes with other prices follow at once. The best is laid
//! and measured exactly.
//!
//! - `grid`, `way`: places on the board, and ways over them
//! - `brushes`: how wide the tracks of each net are, and its vias
//! - `walls`, `paint`: what stays where it is
//! - `spacing`, `traffic`: how far nets keep apart, and which are where now
//! - `pours`: the filled areas, which nets are joined to like to a track
//! - `ground`: all of these together
//! - `task`, `pieces`: what has to be joined, and what is by now
//! - `seek`, `look`, `prices`: the cheapest way between two pieces
//! - `join`: all pieces of one net
//! - `rounds`, `settle`: all nets together, and what comes after
//! - `tries`: goes with different prices
//! - `lay`: tracks and vias, measured exactly

mod brushes;
mod grid;
mod ground;
mod join;
mod lay;
mod look;
mod paint;
mod pieces;
mod pours;
mod prices;
mod rounds;
mod seek;
mod settle;
mod spacing;
mod task;
#[cfg(test)]
mod tests;
mod traffic;
mod tries;
mod walls;
mod way;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ecad_connect::{Connectivity, ItemId};
use ecad_edit::{Command, Laying, New};
use ecad_model::{LayerId, NetId, Nm, Zone};

use crate::route::Laid;
use crate::world::World;
use ground::Ground;

/// Which nets are routed, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct ManyOptions {
    /// The nets, or none for every net with connections to make.
    pub nets: Vec<NetId>,
    /// The layers that tracks may be laid on, or none for all copper layers.
    pub layers: Vec<LayerId>,
    /// How many goes with different prices there may be. All but the first are for when that leaves something open.
    pub tries: usize,
}

impl Default for ManyOptions {
    fn default() -> Self {
        Self {
            nets: Vec::new(),
            layers: Vec::new(),
            tries: 12,
        }
    }
}

/// How far the work has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// So many nets still get in the way of others.
    Meeting(usize),
    /// None does any more, and the tracks are made shorter.
    Shortening,
}

/// For stopping it and following it from another thread.
#[derive(Clone, Copy, Default)]
pub struct Watch<'a> {
    pub stop: Option<&'a AtomicBool>,
    pub progress: Option<&'a (dyn Fn(Progress) + Sync)>,
}

impl Watch<'_> {
    /// Whether whoever watches wants no more of it.
    pub fn is_stopped(&self) -> bool {
        self.stop.is_some_and(|stop| stop.load(Ordering::Relaxed))
    }

    fn tell(&self, progress: Progress) {
        if let Some(tell) = self.progress {
            tell(progress);
        }
    }
}

/// A connection that could not be made.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenConnection {
    pub net: NetId,
    /// The two pieces of copper that it is between. What is new is in them by where it comes once it is laid.
    pub from: Vec<ItemId>,
    pub to: Vec<ItemId>,
}

/// New tracks and vias. Nothing of it is on the board yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Many {
    pub laid: Laid,
    /// How many connections were to be made.
    pub wanted: usize,
    pub open: Vec<OpenConnection>,
    /// How many places were looked at, which says how much work it was whatever the machine.
    pub work: u64,
}

impl Many {
    /// Lays it all, as one step. `None` when there is nothing to lay.
    pub fn command(&self) -> Option<Command> {
        if self.laid == Laid::default() {
            return None;
        }
        let tracks = self.laid.tracks.iter().cloned().map(New::Track);
        let vias = self.laid.vias.iter().cloned().map(New::Via);
        Some(Command::Route {
            what: Laying::Nets,
            remove: Vec::new(),
            add: tracks.chain(vias).collect(),
        })
    }

    /// How long the new tracks are, and how many vias there are.
    pub fn size(&self) -> (Nm, usize) {
        lay::measure(&self.laid)
    }
}

/// So often what is still open is looked at again, once areas have made way for what is new.
const PASSES: usize = 4;

/// Finds tracks and vias for the open connections of nets. `None` when it was stopped before anything was found.
pub fn route_nets(world: &Arc<World>, options: &ManyOptions, watch: Watch) -> Option<Many> {
    let board = world.board();
    let layers: Vec<LayerId> = board.copper().filter(|layer| options.allows(*layer)).collect();
    let nets = (1..board.nets.len() as u32)
        .map(NetId)
        .filter(|net| options.nets.is_empty() || options.nets.contains(net));
    let nets: Vec<NetId> = nets.collect();
    let mut many = Many::default();
    let mut now = Now::new(world, &many.laid, &watch)?;
    let mut left = now.open(&nets);
    many.wanted = now.missing(&left);
    for _ in 0..PASSES {
        if left.is_empty() || layers.is_empty() {
            break;
        }
        let ground = Ground::new(&now.world, &now.joined, &left, layers.clone());
        let Some((best, work)) = tries::best(&now.world, &ground, options.tries, &watch) else {
            break;
        };
        many.work += work;
        let laid = lay::lay(&now.world, &ground, &best);
        let mut all = many.laid.clone();
        all.tracks.extend(laid.tracks);
        all.vias.extend(laid.vias);
        let Some(next) = Now::new(world, &all, &watch) else {
            break;
        };
        let still = next.open(&nets);
        if next.missing(&still) >= now.missing(&left) {
            break;
        }
        (many.laid, now, left) = (all, next, still);
    }
    if watch.is_stopped() && many.laid == Laid::default() {
        return None;
    }
    many.open = left.iter().flat_map(|&net| now.open_on(net)).collect();
    Some(many)
}

impl ManyOptions {
    fn allows(&self, layer: LayerId) -> bool {
        self.layers.is_empty() || self.layers.contains(&layer)
    }
}

/// The board with what is laid so far, its areas filled again round that.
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
        let has_pad = |items: &Vec<ItemId>| items.iter().any(|item| matches!(item, ItemId::Pad { .. }));
        let mut pieces: Vec<Vec<ItemId>> = self.joined.clusters(net).filter(has_pad).collect();
        pieces.sort_by_key(|items| std::cmp::Reverse(items.len()));
        let mut pieces = pieces.into_iter();
        let Some(from) = pieces.next() else { return Vec::new() };
        let to = pieces.map(|to| OpenConnection {
            net,
            from: from.clone(),
            to,
        });
        to.collect()
    }
}
