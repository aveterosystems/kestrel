//! What a bus can start on: a pad, a via or the end of a track, one for each net.

use std::collections::HashMap;

use ecad_model::{LayerId, LayerSet, NetId, Nm, Point, Rect};
use ecad_rules::ItemId;

use crate::own::OwnCopper;
use crate::route::{Look, ends, find, only};
use crate::world::{Kind, World};

/// Where the track of one net starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BusEnd {
    pub net: NetId,
    pub item: ItemId,
    /// The middle of the pad or via, or the end of the track.
    pub at: Point,
    /// The layers a track can leave it on.
    pub layers: LayerSet,
    /// Half the size of its box.
    pub half: [f64; 2],
}

/// What a click means, on a layer before others. `None` where nothing of a net can be started from.
pub fn bus_end_at(world: &World, at: Point, reach: Nm, layer: LayerId) -> Option<BusEnd> {
    let on = |layers| {
        let look = Look {
            at,
            reach,
            layers,
            net: None,
        };
        find(world, look).filter(|spot| spot.net != NetId::NONE)
    };
    let spot = on(only(layer)).or_else(|| on(world.copper()))?;
    let is_end = match spot.item {
        ItemId::Pad(..) | ItemId::Via(_) => true,
        ItemId::Track(n) => {
            let (start, end) = ends(&world.board().tracks[n as usize]);
            spot.at == start || spot.at == end
        }
        _ => false,
    };
    is_end.then(|| BusEnd {
        net: spot.net,
        item: spot.item,
        at: spot.at,
        layers: spot.layers,
        half: half_box(world, spot.item, spot.at),
    })
}

/// What a box holds that is still to be led on from: loose ends of tracks, and pads and vias that no track leaves. A
/// net with several of them is left out, as nothing says which is meant. When two or more are on `layer`, those on the
/// other side of the board are not meant.
pub fn bus_ends_in(world: &World, area: Rect, layer: LayerId) -> Vec<BusEnd> {
    let mut found: HashMap<NetId, Vec<BusEnd>> = HashMap::new();
    for n in 0..world.len() as u32 {
        let thing = world.thing(n);
        if thing.kind != Kind::Copper || thing.net == NetId::NONE || !area.intersects(&thing.bounds) {
            continue;
        }
        let own = OwnCopper { world, net: thing.net };
        for at in open_places(world, &own, thing.id, thing.joins) {
            let all = found.entry(thing.net).or_default();
            let is_known = all.iter().any(|end| end.item == thing.id && end.at == at);
            if area.contains(at) && !is_known {
                all.push(BusEnd {
                    net: thing.net,
                    item: thing.id,
                    at,
                    layers: thing.joins,
                    half: half_box(world, thing.id, at),
                });
            }
        }
    }
    let on_layer = |ends: &[BusEnd]| ends.iter().filter(|end| end.layers.contains(layer)).count();
    let is_one_side = found.values().filter(|ends| on_layer(ends) > 0).count() > 1;
    if is_one_side {
        found
            .values_mut()
            .for_each(|ends| ends.retain(|end| end.layers.contains(layer)));
    }
    let mut alone: Vec<BusEnd> = found.into_values().filter(|all| all.len() == 1).flatten().collect();
    alone.sort_by_key(|end| end.net.0);
    alone
}

/// The middle of a pad or via without a track, or the ends of a track with nothing at them.
fn open_places(world: &World, own: &OwnCopper, item: ItemId, layers: LayerSet) -> Vec<Point> {
    match item {
        ItemId::Track(n) => {
            let track = own.track(n);
            let (start, end) = ends(track);
            let is_loose = |at: &Point| own.at(*at, only(track.layer), item).is_empty();
            [start, end].into_iter().filter(is_loose).collect()
        }
        ItemId::Pad(..) | ItemId::Via(_) => {
            let Some(at) = middle(world, item) else {
                return Vec::new();
            };
            let is_led = own.at(at, layers, item).iter().any(|id| matches!(id, ItemId::Track(_)));
            if is_led { Vec::new() } else { vec![at] }
        }
        _ => Vec::new(),
    }
}

fn middle(world: &World, item: ItemId) -> Option<Point> {
    match item.find(world.board())? {
        ecad_rules::Item::Via(via) => Some(via.at),
        ecad_rules::Item::Pad(part, pad) => Some(ecad_rules::shape::pad_centre(pad, &part.place)),
        _ => None,
    }
}

pub(super) fn half_box(world: &World, item: ItemId, at: Point) -> [f64; 2] {
    let own = world
        .near(at, at, 0, world.copper())
        .find(|&n| world.thing(n).id == item);
    own.map_or([0.0; 2], |n| {
        let bounds = match item {
            ItemId::Track(n) => Rect::around([at]).grown(world.board().tracks[n as usize].width / 2),
            _ => world.thing(n).body(world.board()).copper.bounds,
        };
        let reach = |low: Nm, high: Nm, at: Nm| (high - at).max(at - low) as f64;
        [
            reach(bounds.min.x, bounds.max.x, at.x),
            reach(bounds.min.y, bounds.max.y, at.y),
        ]
    })
}
