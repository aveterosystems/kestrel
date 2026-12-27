//! Where a bus starts: on a row of pads, vias or loose ends of tracks. And how wide its tracks are and how far apart:
//! as wide as the rules prefer for each net, with the largest clearance between any two neighbours, or as chosen.

use std::fmt;
use std::sync::Arc;

use ecad_model::{LayerId, LayerSet, NetId, Nm, Point, Via};

use super::pick::BusEnd;
use super::row::Row;
use super::{BusRoute, End, Head, Lanes, Run, straight};
use crate::push::{Piece, Pushed, apart};
use crate::room::Room;
use crate::route::{Mode, Options, widths};
use crate::shape::Path;
use crate::tool::{Pen, Tool};
use crate::world::World;

/// Why several nets cannot be routed together from somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoBus {
    NotCopper,
    /// Fewer than two nets.
    TooFew,
    /// Two of them are of one net.
    SameNet,
    /// They do not stand beside each other.
    NoRow,
    /// There is no layer that a track can leave all of them on.
    NoLayer,
}

impl fmt::Display for NoBus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotCopper => "Choose a copper layer to route on.",
            Self::TooFew => "Choose pads of at least two nets.",
            Self::SameNet => "Choose one pad for each net.",
            Self::NoRow => "Choose pads in a single row.",
            Self::NoLayer => "The pads share no layer that their nets may be routed on.",
        })
    }
}

impl std::error::Error for NoBus {}

impl BusRoute {
    /// Starts on one pad, via or end of a track of each net, with the pointer at `at`.
    pub fn start(world: Arc<World>, ends: &[BusEnd], at: Point, options: Options) -> Result<Self, NoBus> {
        if !world.copper().contains(options.layer) {
            return Err(NoBus::NotCopper);
        }
        if ends.len() < 2 {
            return Err(NoBus::TooFew);
        }
        let mut nets: Vec<NetId> = ends.iter().map(|end| end.net).collect();
        nets.sort_by_key(|net| net.0);
        if nets.windows(2).any(|two| two[0] == two[1]) {
            return Err(NoBus::SameNet);
        }
        let allowed = allowed(&world, &nets).0;
        let shared = LayerSet(ends.iter().fold(allowed, |all, end| all & end.layers.0));
        let layer = Some(options.layer).filter(|&layer| shared.contains(layer));
        let layer = layer.or_else(|| shared.iter().next()).ok_or(NoBus::NoLayer)?;
        let places: Vec<(Point, [f64; 2])> = ends.iter().map(|end| (end.at, end.half)).collect();
        let (from, order) = Row::of(&places).ok_or(NoBus::NoRow)?;
        let nets: Vec<NetId> = order.iter().map(|&n| ends[n].net).collect();
        let options = Options {
            corners: straight(options.corners),
            ..options
        };
        let lanes = Lanes::on(&world, &nets, layer, &from.at, &options);
        let mut bus = Self {
            wide: wide_room(&world, &nets, &lanes, layer, &options),
            rooms: track_rooms(&world, &nets, &lanes, layer, &options),
            via_rooms: Vec::new(),
            run: Run::on(layer, lanes, from, Pushed::default()),
            world,
            options,
            nets,
            runs: Vec::new(),
            head: Head::default(),
            next: None,
            pointer: at,
            is_done: false,
            pusher: None,
        };
        bus.head = bus.head_to(at);
        Ok(bus)
    }

    /// The layers that all tracks may be on.
    pub(super) fn allowed_layers(&self) -> LayerSet {
        allowed(&self.world, &self.nets)
    }

    /// Ends the run on a row of vias and goes on from them on the next layer.
    pub(super) fn through(&mut self, vias: Vec<Via>) {
        let Some((layer, _)) = self.next.take() else { return };
        let from = super::ends::row_of(&vias);
        self.run.to = Some(End::Vias(vias));
        let lanes = self.lanes_on(layer, &from.at);
        let next = Run::on(layer, lanes, from, self.run.pushed.clone());
        self.runs.push(std::mem::replace(&mut self.run, next));
        self.make_rooms();
    }

    /// How the tracks lie beside each other on a layer, from what is chosen now.
    pub(super) fn lanes_on(&self, layer: LayerId, at: &[Point]) -> Lanes {
        Lanes::on(&self.world, &self.nets, layer, at, &self.options)
    }

    /// The rooms for the layer and lanes of the run.
    pub(super) fn make_rooms(&mut self) {
        let (layer, lanes) = (self.run.layer, &self.run.lanes);
        self.wide = wide_room(&self.world, &self.nets, lanes, layer, &self.options);
        self.rooms = track_rooms(&self.world, &self.nets, lanes, layer, &self.options);
    }
}

impl Lanes {
    fn on(world: &World, nets: &[NetId], layer: LayerId, at: &[Point], options: &Options) -> Self {
        let width = |(&net, &at): (&NetId, &Point)| {
            let allowed = widths(world, net, layer, at);
            match (options.width, options.mode) {
                (None, _) => allowed.usual,
                (Some(width), Mode::Mark) => width.max(1),
                (Some(width), _) => allowed.nearest(width),
            }
        };
        let widths: Vec<Nm> = nets.iter().zip(at).map(width).collect();
        let leg = |n: usize| {
            let pen = Pen {
                net: nets[n],
                width: widths[n],
                layer,
            };
            Piece::Leg(pen, at[n], at[n])
        };
        let all = 0..nets.len();
        let between = |n: usize, m: usize| if n == m { 0.0 } else { apart(world, &leg(n), &leg(m)) };
        let row = |n: usize| all.clone().map(|m| between(n, m)).collect();
        let apart: Vec<Vec<f64>> = all.clone().map(row).collect();
        let halves = |n: usize, m: usize| (widths[n] + widths[m]) as f64 / 2.0;
        let asked = || (1..nets.len()).map(|n| (apart[n - 1][n] - halves(n - 1, n)).round() as Nm);
        let gap = match (options.gap, options.mode) {
            (None, _) => asked().max().unwrap_or(0).max(1),
            (Some(gap), Mode::Mark) => gap.max(1),
            // What the two that may be closest need. The others keep what is theirs below.
            (Some(gap), _) => gap.max(asked().min().unwrap_or(0)).max(1),
        };
        let mut offsets: Vec<f64> = Vec::with_capacity(nets.len());
        for n in all {
            let mut place: f64 = 0.0;
            if n > 0 {
                place = offsets[n - 1] + halves(n - 1, n) + gap as f64;
            }
            if options.mode != Mode::Mark {
                let kept = (0..n).map(|before| offsets[before] + apart[before][n]);
                place = kept.fold(place, f64::max);
            }
            offsets.push(place);
        }
        let middle = offsets.last().copied().unwrap_or(0.0) / 2.0;
        offsets.iter_mut().for_each(|place| *place -= middle);
        Self {
            widths,
            gap,
            offsets,
            apart,
        }
    }
}

impl Run {
    fn on(layer: LayerId, lanes: Lanes, from: Row, pushed: Pushed) -> Self {
        Self {
            layer,
            lanes,
            middle: Path::at(from.middle),
            tracks: from.at.iter().map(|&at| vec![at]).collect(),
            from,
            hold: 0.0,
            to: None,
            pushed,
        }
    }
}

fn allowed(world: &World, nets: &[NetId]) -> LayerSet {
    let all = nets.iter().map(|&net| world.rules().layers_for(net).0);
    LayerSet(all.fold(world.copper().0, |all, layers| all & layers))
}

/// One track as wide as all of them with their gaps, which copper of none of them is in the way of.
fn wide_room(world: &Arc<World>, nets: &[NetId], lanes: &Lanes, layer: LayerId, options: &Options) -> Room {
    let pen = Pen {
        net: nets[0],
        width: lanes.whole().ceil() as Nm,
        layer,
    };
    Room::new(world.clone(), Tool::Track(pen), options.corners).with_mates(nets.iter().copied())
}

fn track_rooms(world: &Arc<World>, nets: &[NetId], lanes: &Lanes, layer: LayerId, options: &Options) -> Vec<Room> {
    let pens = nets.iter().zip(&lanes.widths);
    pens.map(|(&net, &width)| Room::new(world.clone(), Tool::Track(Pen { net, width, layer }), options.corners))
        .collect()
}
