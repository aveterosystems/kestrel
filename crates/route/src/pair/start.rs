//! Where a pair starts: a pad, via or end of a track of one half, with the nearest of the other half beside it.
//! And how wide its tracks are and how far apart: what the tuning profile of the class gives for the layer, from
//! the impedance it was worked out for, or else what the rules ask for pairs.

use std::fmt;
use std::sync::Arc;

use ecad_model::{LayerId, LayerSet, NetId, Nm, Point, Track, TrackShape, Via};
use ecad_rules::{Constraint, Item};

use super::{End, Head, PairRoute, Run};
use crate::push::Pushed;
use crate::room::Room;
use crate::route::{Look, Mode, Options, Spot, Widths, find, only, widths};
use crate::shape::{Corners, Path};
use crate::tool::{Pen, Tool};
use crate::world::World;

/// Why a pair cannot start somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPair {
    NotCopper,
    /// Nothing of a net is there.
    NothingThere,
    /// The net is not one half of a pair.
    NoPartner,
    /// Nothing of the other half is near.
    PartnerFar,
}

impl fmt::Display for NoPair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotCopper => "Choose a copper layer to route on.",
            Self::NothingThere => "Start on a pad of a pair, such as D+ or D−.",
            Self::NoPartner => "Not a differential pair. Pair names end in + and −, or P and N.",
            Self::PartnerFar => "The other half of the pair isn't nearby. Start where both are side by side.",
        })
    }
}

impl std::error::Error for NoPair {}

/// How far the other half may be from the first.
const PARTNER_REACH: Nm = 3_000_000;

impl PairRoute {
    /// The layers that both tracks may be on.
    pub(super) fn allowed_layers(world: &World, nets: [NetId; 2]) -> LayerSet {
        let [one, other] = nets.map(|net| world.rules().layers_for(net));
        one.iter().filter(|&layer| other.contains(layer)).collect()
    }

    /// Starts on what is at `at`, which has to be one half of a pair with the other half near.
    pub fn start(world: Arc<World>, at: Point, options: Options) -> Result<Self, NoPair> {
        if !world.copper().contains(options.layer) {
            return Err(NoPair::NotCopper);
        }
        let look = |at, layers, net, reach| Look { at, reach, layers, net };
        let here = only(options.layer);
        let anything = |layers| find(&world, look(at, layers, None, options.reach)).filter(|s| s.net != NetId::NONE);
        // An area of another net often lies under the pad that is meant, so a half of a pair comes first.
        let is_half = |spot: &Spot| world.rules().pair(spot.net).is_some();
        let spot = anything(here)
            .filter(is_half)
            .or_else(|| paired_near(&world, at, options.reach));
        let spot = match spot {
            Some(spot) => spot,
            None if anything(world.copper()).is_some() => return Err(NoPair::NoPartner),
            None => return Err(NoPair::NothingThere),
        };
        let mate = world.rules().pair(spot.net).ok_or(NoPair::NoPartner)?.other;
        let allowed = Self::allowed_layers(&world, [spot.net, mate]);
        let layer = spot.layers.iter().find(|&l| l == options.layer && allowed.contains(l));
        let layer = layer.or_else(|| spot.layers.iter().find(|&l| allowed.contains(l)));
        let layer = layer.or(spot.layers.iter().next());
        let layer = layer.unwrap_or(options.layer);
        let other = find(&world, look(spot.at, only(layer), Some(mate), PARTNER_REACH)).ok_or(NoPair::PartnerFar)?;
        let nets = [spot.net, mate];
        let options = Options {
            corners: match options.corners {
                Corners::Rounded => Corners::FortyFive,
                other => other,
            },
            ..options
        };
        let (width, gap) = sizes(&world, nets, layer, spot.at, &options);
        let from = [spot.at, other.at];
        let mut pair = Self {
            wide: wide_room(&world, nets, width, gap, layer, options.corners),
            rooms: half_rooms(&world, nets, width, layer, options.corners),
            via_rooms: Vec::new(),
            run: Run::on(layer, from, (width, gap), Pushed::default()),
            world,
            options,
            nets,
            width,
            gap,
            runs: Vec::new(),
            head: Head::default(),
            next: None,
            pointer: at,
            is_done: false,
            pusher: None,
        };
        pair.head = pair.head_to(at);
        Ok(pair)
    }

    /// Ends the run on two vias and goes on from them on the next layer.
    pub(super) fn through(&mut self, vias: [Via; 2]) {
        let Some((layer, _)) = self.next.take() else { return };
        self.run.to = Some(End::Vias(Box::new(vias.clone())));
        let pushed = self.run.pushed.clone();
        let done_sizes = self.run.sizes;
        let done = std::mem::replace(
            &mut self.run,
            Run::on(layer, vias.map(|via| via.at), done_sizes, pushed),
        );
        self.runs.push(done);
        self.make_rooms(self.sizes_to_come());
    }

    /// The width and gap for the layer that the run is on.
    pub(super) fn sizes_to_come(&self) -> (Nm, Nm) {
        sizes(&self.world, self.nets, self.run.layer, self.run.from[0], &self.options)
    }

    /// The rooms for the layer that the run is on, at a width and gap.
    pub(super) fn make_rooms(&mut self, (width, gap): (Nm, Nm)) {
        let layer = self.run.layer;
        (self.width, self.gap, self.run.sizes) = (width, gap, (width, gap));
        self.wide = wide_room(&self.world, self.nets, width, gap, layer, self.options.corners);
        self.rooms = half_rooms(&self.world, self.nets, width, layer, self.options.corners);
    }
}

impl Run {
    fn on(layer: LayerId, from: [Point; 2], sizes: (Nm, Nm), pushed: Pushed) -> Self {
        let middle = Point::new((from[0].x + from[1].x) / 2, (from[0].y + from[1].y) / 2);
        Self {
            layer,
            sizes,
            from,
            middle: Path::at(middle),
            hold: 0.0,
            halves: from.map(|at| vec![at]),
            to: None,
            pushed,
        }
    }
}

/// The nearest copper of a half of a pair within reach, on any layer, under whatever else is nearer.
fn paired_near(world: &World, at: Point, reach: Nm) -> Option<Spot> {
    let nets = (0..world.board().nets.len() as u32).map(NetId);
    let halves = nets.filter(|&net| world.rules().pair(net).is_some());
    let near = halves.filter_map(|net| {
        find(
            world,
            Look {
                at,
                reach,
                layers: world.copper(),
                net: Some(net),
            },
        )
    });
    near.min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at)))
}

/// The width of each track and the gap between them on a layer: those chosen as far as the rules allow them, or those
/// the rules prefer. The gap is never less than the clearance between them.
pub(crate) fn sizes(world: &World, nets: [NetId; 2], layer: LayerId, at: Point, options: &Options) -> (Nm, Nm) {
    let profiled = world.rules().profile_sizes(nets[0], layer);
    let allowed = widths(world, nets[0], layer, at);
    let width = match (options.width, options.mode) {
        (None, _) => profiled.map_or(allowed.usual, |(width, _)| width),
        (Some(width), Mode::Mark) => width.max(1),
        (Some(width), _) => allowed.nearest(width),
    };
    let track = |net| Track {
        shape: TrackShape::Line { start: at, end: at },
        width,
        layer,
        net,
        locked: false,
        src: None,
    };
    let (first, second) = (track(nets[0]), track(nets[1]));
    let asked = world.rules().ask(
        Constraint::PairGap,
        Item::Track(&first),
        Some(Item::Track(&second)),
        Some(layer),
    );
    let gap = match options.gap {
        None => profiled.and_then(|(_, gap)| gap).or(asked.opt).unwrap_or(asked.least()),
        Some(gap) => Widths::of(&asked, asked.least()).nearest(gap),
    };
    // The halves are copper of two nets, so the clearance between them holds as well, as KiCad's router keeps it.
    let apart = world.rules().ask(
        Constraint::Clearance,
        Item::Track(&first),
        Some(Item::Track(&second)),
        Some(layer),
    );
    (width, gap.max(apart.least()).max(1))
}

/// One track as wide as both halves and their gap, which copper of either half is not in the way of.
fn wide_room(world: &Arc<World>, nets: [NetId; 2], width: Nm, gap: Nm, layer: LayerId, corners: Corners) -> Room {
    let pen = Pen {
        net: nets[0],
        width: 2 * width + gap,
        layer,
    };
    Room::new(world.clone(), Tool::Track(pen), corners).with_mates([nets[1]])
}

fn half_rooms(world: &Arc<World>, nets: [NetId; 2], width: Nm, layer: LayerId, corners: Corners) -> [Room; 2] {
    nets.map(|net| Room::new(world.clone(), Tool::Track(Pen { net, width, layer }), corners))
}
