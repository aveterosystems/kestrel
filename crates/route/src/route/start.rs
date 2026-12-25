//! Where a route can start, and why it cannot.

use std::fmt;
use std::sync::Arc;

use ecad_model::{NetId, Point};

use super::head::Head;
use super::spot::{Look, Spot, find, only};
use super::trail::Trail;
use super::{Mode, Options, Origin, Route, sizes};
use crate::clash::{Clash, ClashKind};
use crate::room::Room;
use crate::shape::Path;
use crate::tool::{Pen, Tool};
use crate::world::World;

/// Why a route cannot start somewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    /// Tracks belong on copper.
    NotCopper,
    /// A track of this width is too close to something there already.
    NoRoom(Clash),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotCopper => "Choose a copper layer to route on.",
            Self::NoRoom(clash) => match clash.kind {
                ClashKind::Forbidden => "Tracks are not allowed here.",
                ClashKind::Outside => "This is outside the board.",
                ClashKind::Edge => "This is too close to the edge of the board for a track.",
                ClashKind::TooNarrow | ClashKind::TooWide => "Tracks of this width are not allowed here.",
                _ => "There is no room for a track of this width here.",
            },
        })
    }
}

impl std::error::Error for Refusal {}

impl Route {
    /// Starts on what is at `at`, or on nothing and then without a net.
    pub fn start(world: Arc<World>, at: Point, options: Options) -> Result<Self, Refusal> {
        if !world.copper().contains(options.layer) {
            return Err(Refusal::NotCopper);
        }
        let look = |layers| Look {
            at,
            reach: options.reach,
            layers,
            net: None,
        };
        let spot = find(&world, look(only(options.layer))).or_else(|| find(&world, look(world.copper())));
        Self::from(world, at, spot, options)
    }

    fn from(world: Arc<World>, at: Point, spot: Option<Spot>, options: Options) -> Result<Self, Refusal> {
        let origin = Origin {
            at: spot.map_or(at, |spot| spot.at),
            item: spot.map(|spot| spot.item),
            layers: spot.map_or(only(options.layer), |spot| spot.layers),
            end: spot.and_then(|spot| spot.end),
        };
        let own = origin
            .layers
            .iter()
            .next()
            .filter(|_| !origin.layers.contains(options.layer));
        let layer = own.unwrap_or(options.layer);
        let net = spot.map_or(NetId::NONE, |spot| spot.net);
        let widths = sizes::widths(&world, net, layer, origin.at);
        let width = match (options.width, options.mode) {
            (None, _) => widths.usual,
            (Some(width), Mode::Mark) => width.max(1),
            (Some(width), _) => widths.nearest(width),
        };
        let pen = Pen { net, width, layer };
        let mut room = Room::new(world.clone(), Tool::Track(pen), options.corners);
        let mut clashes = room.clashes(origin.at, origin.at).into_iter();
        if let Some(clash) = clashes.find(|clash| options.mode != Mode::Mark || clash.kind == ClashKind::Outside) {
            return Err(Refusal::NoRoom(clash));
        }
        Ok(Self {
            trail: Trail::new(origin.at, width, None),
            pointer: origin.at,
            world,
            options,
            origin,
            stages: Vec::new(),
            pen,
            room,
            next: None,
            via_room: None,
            head: Head::default(),
            arrived: Path::default(),
            is_done: false,
            stop: None,
            pusher: None,
        })
    }

    /// Whether a spot is the via, pad or drawing that the route starts on.
    pub(super) fn is_own_start(&self, spot: &Spot) -> bool {
        let is_whole = !matches!(spot.item, ecad_rules::ItemId::Track(_) | ecad_rules::ItemId::Zone(_));
        self.origin.item == Some(spot.item) && is_whole
    }
}
