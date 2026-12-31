//! The board as it is once something is laid.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_connect::{Connectivity, ItemId as Joined};
use ecad_model::{Board, LayerId, NetId, Zone};

use crate::many::board::whole::is_outside;
use crate::many::lay::exact as lay;
use crate::many::{OpenConnection, Watch};
use crate::route::Laid;
use crate::world::World;

/// The board with what is laid so far, its areas filled again round that.
#[derive(Clone)]
pub(in crate::many) struct Now {
    pub world: Arc<World>,
    pub joined: Connectivity,
}

impl Now {
    /// `None` when it was stopped.
    pub fn new(world: &World, laid: &Laid, watch: &Watch) -> Option<Self> {
        let mut world = lay::world_with(world, laid);
        let is_poured = |zone: &Arc<Zone>| zone.keepout.is_none() && !zone.teardrop;
        if world.board().zones.iter().any(is_poured) {
            world = world.filled(world.board(), watch.stop)?;
        }
        let joined = Connectivity::new(world.board());
        Some(Self { world, joined })
    }

    /// As if ground had no areas on the outer layers but on the one that serves as ground. Tracks cut those apart, so
    /// each ground pad gets its own way down before that, while there is still room for a via.
    pub fn with_ground_beneath(&self) -> Self {
        let board = self.world.board();
        let beneath = ecad_connect::ground_layers(board);
        self.without_areas(&ecad_connect::grounds_on(board, &beneath), |layer| {
            is_outside(board, layer) && !beneath.contains(&layer)
        })
    }

    /// As if these nets had no areas on some layers.
    pub fn without_areas(&self, nets: &BTreeSet<NetId>, is_gone: impl Fn(LayerId) -> bool) -> Self {
        let board = self.world.board();
        if nets.is_empty() {
            return self.clone();
        }
        let zones = board.zones.iter().map(|zone| {
            if !nets.contains(&zone.net) || zone.teardrop || !zone.fills.iter().any(|fill| is_gone(fill.layer)) {
                return zone.clone();
            }
            let mut zone = Zone::clone(zone);
            zone.fills.retain(|fill| !is_gone(fill.layer));
            Arc::new(zone)
        });
        let board = Board {
            zones: Arc::new(zones.collect()),
            ..board.clone()
        };
        let world = Arc::new(World::new(Arc::new(self.world.rules().after(&board))));
        let joined = Connectivity::new(world.board());
        Self { world, joined }
    }

    /// Without the new tracks and vias that are joined to nothing but each other. They led to a piece of an area that is
    /// gone since the areas were filled round what was laid after them. `None` when there are none, or it was stopped.
    pub fn without_strays(&self, world: &World, laid: &Laid, watch: &Watch) -> Option<(Self, Laid)> {
        let old = world.board();
        let is_new = |item: &Joined| match *item {
            Joined::Track(n) => n >= old.tracks.len(),
            Joined::Via(n) => n >= old.vias.len(),
            _ => false,
        };
        let nets = (1..old.nets.len() as u32).map(NetId);
        let strays = nets.flat_map(|net| self.joined.clusters(net));
        let strays: BTreeSet<Joined> = strays.filter(|items| items.iter().all(is_new)).flatten().collect();
        if strays.is_empty() {
            return None;
        }
        let mut kept = laid.clone();
        let (mut tracks, mut vias) = (old.tracks.len().., old.vias.len()..);
        let stays = |item: Option<Joined>| item.is_none_or(|item| !strays.contains(&item));
        kept.tracks.retain(|_| stays(tracks.next().map(Joined::Track)));
        kept.vias.retain(|_| stays(vias.next().map(Joined::Via)));
        Some((Self::new(world, &kept, watch)?, kept))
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
