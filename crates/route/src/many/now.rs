//! The board as it is once something is laid.

use std::sync::Arc;

use ecad_connect::{Connectivity, ItemId as Joined};
use ecad_model::{NetId, Zone};

use super::{OpenConnection, Watch, lay};
use crate::route::Laid;
use crate::world::World;

/// The board with what is laid so far, its areas filled again round that.
#[derive(Clone)]
pub(super) struct Now {
    pub world: Arc<World>,
    pub joined: Connectivity,
}

impl Now {
    /// `None` when it was stopped.
    pub fn new(world: &World, laid: &Laid, watch: &Watch) -> Option<Self> {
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
    pub fn open(&self, nets: &[NetId]) -> Vec<NetId> {
        self.joined.nets_to_route(nets.iter().copied())
    }

    pub fn missing(&self, nets: &[NetId]) -> usize {
        nets.iter().map(|&net| self.joined.missing_on(net)).sum()
    }

    /// What is not joined yet on a net: its pieces with pads, each with the largest.
    pub fn open_on(&self, net: NetId) -> Vec<OpenConnection> {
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
