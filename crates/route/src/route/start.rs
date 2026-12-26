//! Where a route can start, and why it cannot.

use std::fmt;
use std::sync::Arc;

use ecad_model::{LayerId, NetId, Point};

use super::head::Head;
use super::neck::Neck;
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

/// The layer to start on: the one asked for if it has the copper and may have tracks of the net, or else another.
fn layer_of(world: &World, origin: &Origin, net: NetId, options: &Options) -> LayerId {
    let allowed = world.rules().layers_for(net);
    let is_good = |layer: &LayerId| options.mode == Mode::Mark || allowed.contains(*layer);
    let on_copper = || origin.layers.iter();
    let asked = Some(options.layer).filter(|&layer| origin.layers.contains(layer));
    let good = asked.filter(is_good).or_else(|| on_copper().find(is_good));
    good.or(asked).or_else(|| on_copper().next()).unwrap_or(options.layer)
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotCopper => "Choose a copper layer to route on.",
            Self::NoRoom(clash) => match clash.kind {
                ClashKind::Forbidden => "Tracks aren't allowed here.",
                ClashKind::Outside => "Outside the board.",
                ClashKind::Edge => "Too close to the board edge.",
                ClashKind::TooNarrow | ClashKind::TooWide => "Tracks this wide aren't allowed here.",
                _ => "No room for a track this wide here.",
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
        let net = spot.map_or(NetId::NONE, |spot| spot.net);
        let layer = layer_of(&world, &origin, net, &options);
        let widths = sizes::widths(&world, net, layer, origin.at);
        let width = match (options.width, options.mode) {
            (None, _) => widths.usual,
            (Some(width), Mode::Mark) => width.max(1),
            (Some(width), _) => widths.nearest(width),
        };
        let pen = Pen { net, width, layer };
        let mut room = Room::new(world.clone(), Tool::Track(pen), options.corners);
        let neck = Neck::new(&world, pen, options.corners);
        let mut clashes = room.clashes(origin.at, origin.at).into_iter();
        let clash = clashes.find(|clash| options.mode != Mode::Mark || clash.kind == ClashKind::Outside);
        let mut route = Self {
            trail: Trail::new(origin.at, width, None),
            pointer: origin.at,
            world,
            options,
            origin,
            stages: Vec::new(),
            pen,
            room,
            neck,
            next: None,
            via_room: None,
            head: Head::default(),
            arrived: Path::default(),
            is_done: false,
            stop: None,
            pusher: None,
        };
        match clash {
            Some(clash) if !route.can_leave_on_neck() => Err(Refusal::NoRoom(clash)),
            _ => Ok(route),
        }
    }

    /// Whether a spot is the via, pad or drawing that the route starts on.
    pub(super) fn is_own_start(&self, spot: &Spot) -> bool {
        let is_whole = !matches!(spot.item, ecad_rules::ItemId::Track(_) | ecad_rules::ItemId::Zone(_));
        self.origin.item == Some(spot.item) && is_whole
    }
}
