//! Placing a via at each place that has room, kept apart from those placed before.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_edit::{Command, Laying, New};
use ecad_model::{LayerId, NetId, Nm, Point, Via, ViaKind};
use ecad_rules::shape::{Core, Outline, Part};
use ecad_rules::{Constraint, ItemId};

use super::Stitched;
use crate::place::{ViaOptions, place_via};
use crate::route::Mode;
use crate::teardrops::is_off_rim;
use crate::world::{Kind, World};

/// Places a through via at each place where it fits as it is, without moving it onto a pad or a track.
pub(super) fn place_all(
    world: &Arc<World>,
    places: Vec<Point>,
    net: NetId,
    size: Option<(Nm, Nm)>,
    laying: Laying,
) -> Stitched {
    let options = ViaOptions {
        net: Some(net),
        kind: ViaKind::Through,
        span: (LayerId(0), LayerId(0)),
        size,
        mode: Mode::Stop,
        reach: 0,
    };
    let mut kept = Kept::default();
    for at in places {
        let Ok(placed) = place_via(world, at, &options) else {
            continue;
        };
        let apart = placed.via.drill + world.rules().largest(Constraint::HoleToHole);
        let via = &placed.via;
        let fits = via.at == at
            && joins_layers(world, at, net)
            && !touches_own_copper(world, via, true)
            && keeps_planes_whole(world, via);
        if fits && kept.is_apart(at, apart.max(placed.via.size)) {
            kept.add(placed.via);
        }
    }
    let vias = kept.vias;
    let command = (!vias.is_empty()).then(|| Command::Route {
        what: laying,
        remove: Vec::new(),
        add: vias.iter().cloned().map(New::Via).collect(),
    });
    Stitched { vias, command }
}

/// The vias placed so far, by squares a millimetre wide so that only near ones are measured.
#[derive(Default)]
struct Kept {
    vias: Vec<Via>,
    squares: HashMap<(i64, i64), Vec<usize>>,
}

const SQUARE: Nm = 1_000_000;

impl Kept {
    fn is_apart(&self, at: Point, apart: Nm) -> bool {
        let reach = apart / SQUARE + 1;
        let (x, y) = square(at);
        (x - reach..=x + reach).all(|i| {
            (y - reach..=y + reach).all(|j| {
                let mut near = self.squares.get(&(i, j)).into_iter().flatten();
                near.all(|&n| self.vias[n].at.distance(at) >= apart as f64)
            })
        })
    }

    fn add(&mut self, via: Via) {
        self.squares.entry(square(via.at)).or_default().push(self.vias.len());
        self.vias.push(via);
    }
}

/// Whether filled copper of the net is under the place on two layers or more, as a via joined on one layer alone
/// is dangling to KiCad (`CONNECTIVITY_DATA::TestTrackEndpointDangling`) and joins nothing to anything.
fn joins_layers(world: &World, at: Point, net: NetId) -> bool {
    let layers = world.copper().iter();
    layers
        .filter(|&layer| world.pour_at(at, std::iter::once(layer).collect(), Some(net)).is_some())
        .nth(1)
        .is_some()
}

/// Whether the via touches a track or via of its own net, or a pad if those count. The rules let it, but it leaves a
/// track end off its middle (KiCad's `track_not_centered_on_via`) or a hole in a pad.
pub(super) fn touches_own_copper(world: &World, via: &Via, pads_count: bool) -> bool {
    let disc = Outline::new(vec![Part::new(Core::Point(via.at), via.size as f64 / 2.0)]);
    world.near(via.at, via.at, via.size / 2, world.copper()).any(|n| {
        let thing = world.thing(n);
        let is_own = thing.kind == Kind::Copper
            && thing.net == via.net
            && match thing.id {
                ItemId::Zone(_) => false,
                ItemId::Pad(..) => pads_count,
                _ => true,
            };
        is_own && thing.body(world.board()).copper.touches(&disc)
    })
}

/// Whether the hole the via makes in each area of another net it passes through has copper round it at least a
/// via wide, so that a grid of them cannot cut a narrow part of a plane through.
// shortcut: judged by each place alone against the area as last filled; refill and check what stays joined when
// someone finds a plane cut through all the same.
pub(super) fn keeps_planes_whole(world: &World, via: &Via) -> bool {
    let board = world.board();
    world.pours_at(via.at).filter(|hit| hit.net != via.net).all(|hit| {
        let zone = &board.zones[hit.zone as usize];
        let fill = &zone.fills[hit.fill as usize];
        let least = (via.size / 2 + zone.clearance + via.size) as f64;
        is_off_rim(&fill.outline, via.at, least)
    })
}

fn square(p: Point) -> (i64, i64) {
    (p.x.div_euclid(SQUARE), p.y.div_euclid(SQUARE))
}
