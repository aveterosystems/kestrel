//! Where the via of one pad goes, and the short track to it.
//!
//! In a grid of balls the via stands in the middle of the four balls round it, a "dog bone", in the quarter the
//! pad is in when fanning out and towards the middle when fanning in. Other parts get it straight out from the
//! pad, as close as the rules allow. A via in the pad needs no track, where the board's via rules allow it.

use std::sync::Arc;

use ecad_model::{Nm, Placement, Point, ViaKind};

use super::pads::Chosen;
use super::part::Field;
use super::{Direction, FanoutOptions, NotFanned, Pattern};
use crate::room::Room;
use crate::route::{Laid, drill, widths};
use crate::shape::Corners;
use crate::tool::{Pen, Tool};
use crate::world::World;

/// How far apart the places tried straight out from a pad are, and how many of them.
const STEP: Nm = 50_000;
const STEPS: Nm = 40;

/// The track and via for a pad, or the via alone when it is in the pad.
pub(super) fn place(
    world: &Arc<World>,
    field: &Field,
    place: Placement,
    pad: &Chosen,
    options: &FanoutOptions,
) -> Result<Laid, NotFanned> {
    let board = world.board();
    let kind = board.kind_of_span(options.via);
    let span = match kind {
        ViaKind::Through => board.through_span().map_or(options.via.layers, |span| span.layers),
        _ => options.via.layers,
    };
    let via_size = drill(world, pad.net, pad.at, kind, span, options.size).size;
    let mut via_room: Option<Room> = None;
    for offset in offsets(field, pad, options, via_size) {
        let at = pad.at + offset.rotated(place.angle);
        if world.is_outside(at) {
            continue;
        }
        let drill = drill(world, pad.net, at, kind, span, options.size);
        if via_room.as_ref().is_none_or(|room| *room.tool() != Tool::Via(drill)) {
            via_room = Some(Room::new(world.clone(), Tool::Via(drill), Corners::FortyFive));
        }
        if !via_room.as_mut().is_some_and(|room| room.is_clear(at, at)) {
            continue;
        }
        let via = drill.via(at);
        if offset == Point::default() {
            let vias = vec![via];
            return Ok(Laid {
                tracks: Vec::new(),
                vias,
            });
        }
        if let Some(track) = track_to(world, pad, at) {
            return Ok(Laid {
                tracks: vec![track],
                vias: vec![via],
            });
        }
    }
    Err(NotFanned::NoRoom)
}

/// The track from the pad to a via, as wide as the rules prefer or else as narrow as they allow.
fn track_to(world: &Arc<World>, pad: &Chosen, at: Point) -> Option<ecad_model::Track> {
    let allowed = widths(world, pad.net, pad.layer, pad.at);
    let mut sizes = vec![allowed.usual];
    if allowed.least < allowed.usual {
        sizes.push(allowed.least);
    }
    sizes.into_iter().find_map(|width| {
        let pen = Pen {
            net: pad.net,
            width,
            layer: pad.layer,
        };
        let mut room = Room::new(world.clone(), Tool::Track(pen), Corners::FortyFive);
        room.is_clear(pad.at, at).then(|| pen.leg(pad.at, at))
    })
}

/// The places to try for the via, from the pad's middle in the part's own coordinates, the best first.
fn offsets(field: &Field, pad: &Chosen, options: &FanoutOptions, via_size: Nm) -> Vec<Point> {
    let mut offsets = Vec::new();
    if options.pattern == Pattern::InPad {
        offsets.push(Point::default());
    }
    let away = match options.direction {
        Direction::Outward => 1,
        Direction::Inward => -1,
    };
    let (x, y) = field.quarter(pad.local);
    let (x, y) = (x * away, y * away);
    match field.pitch.filter(|_| field.is_grid) {
        Some(pitch) => {
            let half = pitch / 2;
            let corners = [(x, y), (x, -y), (-x, y), (-x, -y)];
            offsets.extend(corners.map(|(x, y)| Point::new(x * half, y * half)));
        }
        None => {
            // The ring of the via starts where the pad ends, as a pad is no wider than it is long.
            let (dx, dy) = straight_out(field, pad.local, away);
            let start = (pad.size + via_size) / 2;
            offsets.extend((0..=STEPS).map(|n| Point::new(dx * (start + n * STEP), dy * (start + n * STEP))));
        }
    }
    offsets
}

/// The axis that leads out of the field from a pad: across the side the pad stands on.
fn straight_out(field: &Field, local: Point, away: Nm) -> (Nm, Nm) {
    let middle = field.middle();
    let (dx, dy) = ((local.x - middle.x) as f64, (local.y - middle.y) as f64);
    let half_x = ((field.bounds.max.x - field.bounds.min.x) as f64 / 2.0).max(1.0);
    let half_y = ((field.bounds.max.y - field.bounds.min.y) as f64 / 2.0).max(1.0);
    let sign = |d: f64| if d < 0.0 { -away } else { away };
    if dx.abs() * half_y >= dy.abs() * half_x {
        (sign(dx), 0)
    } else {
        (0, sign(dy))
    }
}
