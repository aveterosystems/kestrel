//! More vias where one is too few for what its tracks may carry.
//!
//! A track may carry what warms it as much as the design allows, and what goes through a via is at most the second
//! largest of what comes to it on its layers. Areas bring as much as anything takes. Both follow from
//! [`current`](crate::current).

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_connect::ItemId as Joined;
use ecad_model::{LayerId, NetId, Nm, Point, Via};
use ecad_rules::{Item, ItemId};

use crate::current::{self, PLATING};
use crate::many::Watch;
use crate::many::board::now::Now;
use crate::many::board::walls::{FROM_PAD, from_solder};
use crate::many::lay::exact::{first_clashes, world_with};
use crate::many::nets::task::named;
use crate::many::widths::brushes::beside;
use crate::many::widths::necks::nearest_pad;
use crate::room::{NOWHERE, Room};
use crate::route::{Laid, widths};
use crate::shape::Corners;
use crate::tool::{Drill, Pen, Tool};
use crate::world::World;

/// A place where tracks may carry more than its vias.
#[derive(Clone, Debug, PartialEq)]
pub struct FewVias {
    pub net: NetId,
    /// The nearest pad of the net.
    pub pad: ItemId,
    pub at: Point,
    pub has: usize,
    pub needs: usize,
}

/// So many directions are tried round a via.
const WAYS: usize = 16;

/// What comes to a via on one layer.
#[derive(Clone, Copy, Debug, Default)]
struct Side {
    amps: f64,
    /// How wide the track is meant to be.
    width: Nm,
    /// The filled piece, by its zone and its place there.
    fill: Option<(usize, usize)>,
}

type Sides = BTreeMap<LayerId, Side>;

/// Lays them beside the new vias that need them, joined on the same layers. Those of a trunk need them for all that it
/// is wide, also where somebody drew it. Gives the places without room. Everything stays as it was where that would cut
/// something off.
pub(in crate::many) fn add(
    world: &World,
    now: &mut Now,
    laid: &mut Laid,
    (trunks, watch): (&[NetId], &Watch),
) -> Vec<FewVias> {
    let mut places: Vec<Place> = short_of(now, laid, trunks);
    if places.is_empty() {
        return Vec::new();
    }
    let mut rooms = Rooms::default();
    places.iter_mut().for_each(|place| place.grow(&now.world, &mut rooms));
    // Each has room beside what is there. Two new ones may still be too close to each other.
    loop {
        let new = together(&places);
        let clash = first_clashes(&world_with(&now.world, &new), &new);
        if clash.is_empty() {
            break;
        }
        let wrong = places.iter_mut().filter(|place| clash.contains(&place.via.net));
        wrong.for_each(|place| place.new = Laid::default());
    }
    let new = together(&places);
    if new != Laid::default() {
        let mut all = laid.clone();
        all.tracks.extend(new.tracks);
        all.vias.extend(new.vias);
        let missing = |now: &Now| now.joined.missing();
        match Now::new(world, &all, watch).filter(|next| missing(next) <= missing(now)) {
            Some(next) => (*now, *laid) = (next, all),
            None => places.iter_mut().for_each(|place| place.new = Laid::default()),
        }
    }
    places.iter().filter_map(|place| place.few(&now.world)).collect()
}

fn together(places: &[Place]) -> Laid {
    let mut all = Laid::default();
    for place in places {
        all.tracks.extend(place.new.tracks.iter().cloned());
        all.vias.extend(place.new.vias.iter().cloned());
    }
    all
}

/// A new via that is not enough by itself, and what is laid beside it.
struct Place {
    via: Via,
    sides: Sides,
    needs: usize,
    /// Whether the rules ask for that. More for a trunk is only better, as nobody knows how much of its current goes
    /// through each via.
    is_asked: bool,
    new: Laid,
}

fn short_of(now: &Now, laid: &Laid, trunks: &[NetId]) -> Vec<Place> {
    let vias = &now.world.board().vias;
    let first = vias.len() - laid.vias.len();
    let vias = vias.iter().zip(0..);
    let vias = vias.filter(|(via, n)| *n >= first || trunks.contains(&via.net));
    // The width of a pair is for its impedance, and more vias would spoil that.
    let vias = vias.filter(|(via, _)| !now.world.rules().is_side_by_side(via.net));
    let places = vias.filter_map(|(via, n)| {
        let needs = |sides: &Sides| (carried(sides) / current::of_via(via.drill, PLATING)).ceil() as usize;
        let is_asked = needs(&sides(now, n, false)) > 1;
        let sides = sides(now, n, trunks.contains(&via.net));
        let needs = needs(&sides);
        (needs > 1).then(|| Place {
            via: via.clone(),
            sides,
            needs,
            is_asked,
            new: Laid::default(),
        })
    });
    places.collect()
}

fn sides(now: &Now, via: usize, is_trunk: bool) -> Sides {
    let board = now.world.board();
    let (first, last) = (board.copper().next(), board.copper().last());
    let mut sides = Sides::new();
    let mut add = |layer: LayerId, width: Nm| {
        let is_outside = [first, last].contains(&Some(layer));
        let amps = current::of_track(width, current::copper_of(board, layer), is_outside);
        let side = sides.entry(layer).or_default();
        side.amps = side.amps.max(amps);
        side.width = side.width.max(width);
    };
    let joined = now.joined.joined_to(Joined::Via(via));
    for other in &joined {
        match other {
            Joined::Track(n) => {
                let track = &board.tracks[*n];
                let asked = asked(&now.world, track.net, track.layer);
                add(track.layer, if is_trunk { asked.max(track.width) } else { asked });
            }
            // A pad right on a via takes what a track to it would.
            Joined::Pad { .. } => {
                let found = named(*other).and_then(|id| id.find(board));
                if let Some(Item::Pad(_, pad)) =
                    found.filter(|pad| matches!(pad, Item::Pad(_, pad) if pad.drill.is_none()))
                {
                    let layers = pad
                        .layers
                        .iter()
                        .filter(|&layer| board.copper().any(|copper| copper == layer));
                    layers.for_each(|layer| add(layer, asked(&now.world, pad.net, layer)));
                }
            }
            _ => {}
        }
    }
    for other in &joined {
        let Joined::Fill { zone, fill } = *other else { continue };
        if let Some(piece) = board.zones.get(zone).and_then(|zone| zone.fills.get(fill)) {
            let side = sides.entry(piece.layer).or_default();
            (side.amps, side.fill) = (f64::INFINITY, Some((zone, fill)));
        }
    }
    sides
}

/// How wide a track has to be for its current. One that may be narrower anywhere needs no more than that.
fn asked(world: &World, net: NetId, layer: LayerId) -> Nm {
    let neck = world.board().neck_of(net).filter(|neck| neck.longest == Nm::MAX);
    neck.map_or_else(|| widths(world, net, layer, NOWHERE).usual, |neck| neck.width)
}

/// What may go through a via from any side to all others. Two areas have nothing that says how much.
fn carried(sides: &Sides) -> f64 {
    let mut amps: Vec<f64> = sides.values().map(|side| side.amps).collect();
    amps.sort_by(|a, b| b.total_cmp(a));
    amps.get(1).copied().filter(|amps| amps.is_finite()).unwrap_or(0.0)
}

/// The room for each tool that was asked about.
#[derive(Default)]
struct Rooms(Vec<Room>);

impl Rooms {
    fn is_clear(&mut self, world: &Arc<World>, tool: Tool, a: Point, b: Point) -> bool {
        let known = self.0.iter().position(|room| *room.tool() == tool);
        let at = known.unwrap_or_else(|| {
            self.0.push(Room::new(world.clone(), tool, Corners::FortyFive));
            self.0.len() - 1
        });
        self.0[at].is_clear(a, b)
    }
}

impl Place {
    /// Adds vias as long as some are missing and there is room, each beside one that is there.
    fn grow(&mut self, world: &Arc<World>, rooms: &mut Rooms) {
        let drill = self.drill(world);
        let apart = beside(world, &drill) as f64;
        while self.new.vias.len() + 1 < self.needs {
            let from: Vec<Point> = std::iter::once(&self.via)
                .chain(&self.new.vias)
                .map(|via| via.at)
                .collect();
            let ways = from
                .iter()
                .flat_map(|&from| (0..WAYS).map(move |n| (n, from, around(from, apart, n))));
            let is_apart = |at: Point| from.iter().all(|other| other.distance(at) >= apart - 2.0);
            let mut ways: Vec<_> = ways.filter(|(_, _, at)| is_apart(*at)).collect();
            // In rows and as close together as can be, and aslant only where there is no other room.
            let far = |at: Point| from.iter().map(|other| other.distance(at)).sum::<f64>();
            let order = |(n, _, at): &(usize, Point, Point)| (n % (WAYS / 4) != 0, far(*at));
            ways.sort_by(|a, b| order(a).partial_cmp(&order(b)).unwrap_or(std::cmp::Ordering::Equal));
            // Off the pads of the net if there is room, or else only out of them.
            let room = [FROM_PAD, 0.0].into_iter().find_map(|from_pad| {
                let mut ways = ways
                    .iter()
                    .filter(|(_, _, at)| !is_near_solder(world, &drill, *at, from_pad));
                ways.find_map(|&(_, from, at)| Some((at, self.stubs(world, rooms, from, at)?)))
            });
            let Some((at, stubs)) = room else { return };
            self.new.vias.push(Via { at, ..self.via.clone() });
            self.new.tracks.extend(stubs);
        }
    }

    fn drill(&self, world: &World) -> Drill {
        Drill {
            net: self.via.net,
            size: self.via.size,
            hole: self.via.drill,
            kind: self.via.kind,
            span: self.via.span,
            on: world.copper(),
            is_cut: false,
            cover: self.via.cover,
        }
    }

    /// The tracks from a via to another place for one, on the layers where no area joins them. `None` without room.
    fn stubs(&self, world: &Arc<World>, rooms: &mut Rooms, from: Point, at: Point) -> Option<Vec<ecad_model::Track>> {
        let drill = self.drill(world);
        if !rooms.is_clear(world, Tool::Via(drill), at, at) {
            return None;
        }
        let mut stubs = Vec::new();
        for (&layer, side) in &self.sides {
            if let Some((zone, fill)) = side.fill {
                let hits = world
                    .pours_at(at)
                    .any(|hit| (hit.zone as usize, hit.fill as usize) == (zone, fill));
                if hits {
                    continue;
                }
                return None;
            }
            let mut widths = [side.width, side.width.min(self.via.size)].into_iter();
            let pen = widths.find_map(|width| {
                let pen = Pen {
                    net: self.via.net,
                    width,
                    layer,
                };
                rooms.is_clear(world, Tool::Track(pen), from, at).then_some(pen)
            })?;
            stubs.push(pen.leg(from, at));
        }
        Some(stubs)
    }

    fn few(&self, world: &World) -> Option<FewVias> {
        let has = 1 + self.new.vias.len();
        (self.is_asked && has < self.needs).then_some(FewVias {
            net: self.via.net,
            pad: nearest_pad(world, self.via.net, self.via.at)?,
            at: self.via.at,
            has,
            needs: self.needs,
        })
    }
}

/// One of the places round a via.
fn around(from: Point, apart: f64, n: usize) -> Point {
    let turn = std::f64::consts::TAU * n as f64 / WAYS as f64;
    // Rounded outwards, so that it is never too near, but for what is only the last digit of a right angle.
    let out = |part: f64| ((part * apart).abs() - 1e-3).ceil().max(0.0).copysign(part) as Nm;
    from + Point::new(out(turn.cos()), out(turn.sin()))
}

/// Whether a hole there is in a pad of the net that has solder on it, or nearer than `from_pad` to one.
fn is_near_solder(world: &World, drill: &Drill, at: Point, from_pad: f64) -> bool {
    let near = world.near(at, at, drill.size + FROM_PAD as Nm, world.copper());
    let mut own = near.filter(|&n| world.thing(n).net == drill.net);
    own.any(|n| {
        let need = from_solder(world, n, drill).map(|need| (need + from_pad) as Nm);
        need.is_some_and(|need| world.thing(n).body(world.board()).copper.grown(need).contains(at))
    })
}
