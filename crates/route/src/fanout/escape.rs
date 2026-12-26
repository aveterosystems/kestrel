//! Carrying fanned-out nets from under a part to its outside.
//!
//! Each via gets a track on one of the chosen layers, laid by the router as it walks round what is in the way, to
//! just past the nearest side of the part. Vias nearest a side go first, so that those further in find the room
//! between them. A net that cannot get out on one layer tries the next.

use std::sync::Arc;

use ecad_model::{LayerId, Nm, Placement, Point, mm};

use super::NotEscaped;
use super::part::Field;
use super::rounds::Rounds;
use crate::route::{Laid, Mode, Options, Route};
use crate::shape::Corners;
use crate::world::World;

/// A via to carry out, and where to.
pub(super) struct Exit {
    /// Which of the fanned-out pads it is for.
    pub pad: usize,
    pub from: Point,
    pub to: Point,
    /// How far the via is in from the nearest side, which says who goes first.
    depth: Nm,
}

impl Exit {
    pub fn new(pad: usize, via: Point, field: &Field, place: Placement) -> Self {
        let local = (via - place.at).rotated(-place.angle);
        let beyond = field.bounds.grown(field.pitch.unwrap_or(mm(1.0)));
        let to = match field.nearest_side(local) {
            (-1, _) => Point::new(beyond.min.x, local.y),
            (1, _) => Point::new(beyond.max.x, local.y),
            (_, -1) => Point::new(local.x, beyond.min.y),
            _ => Point::new(local.x, beyond.max.y),
        };
        Self {
            pad,
            from: via,
            to: place.apply(to),
            depth: field.depth(local),
        }
    }
}

/// Carries each exit out on the first of `layers` where there is a way, and gives the layer, or why not, in the
/// order of `exits`.
pub(super) fn escape(
    rounds: &mut Rounds,
    mut exits: Vec<Exit>,
    layers: &[LayerId],
) -> Vec<(usize, Result<LayerId, NotEscaped>)> {
    exits.sort_by_key(|exit| exit.depth);
    let mut found = Vec::new();
    for &layer in layers {
        let tried = rounds.run(exits, |world, exit| way_out(world, exit, layer));
        exits = Vec::new();
        for (exit, result) in tried {
            match result {
                Ok(_) => found.push((exit.pad, Ok(layer))),
                Err(_) => exits.push(exit),
            }
        }
    }
    found.extend(exits.into_iter().map(|exit| (exit.pad, Err(NotEscaped::NoWay))));
    found
}

/// The router's way from the via to past the side of the part on one layer, walking round what is in its way.
fn way_out(world: &Arc<World>, exit: &Exit, layer: LayerId) -> Result<Laid, NotEscaped> {
    let options = Options {
        mode: Mode::WalkAround,
        corners: Corners::FortyFive,
        removes_loops: false,
        ..Options::on(layer)
    };
    let mut route = Route::start(world.clone(), exit.from, options).map_err(|_| NotEscaped::NoWay)?;
    if route.layer() != layer {
        return Err(NotEscaped::NoWay);
    }
    let preview = route.move_to(exit.to);
    let head = preview.head;
    let is_clean = preview.arrives && preview.clashes.is_empty() && head.vias.is_empty() && !head.tracks.is_empty();
    // A way round the whole part is no escape.
    let straight = exit.from.distance(exit.to);
    if !is_clean || head.length() > 2.0 * straight + mm(2.0) as f64 {
        return Err(NotEscaped::NoWay);
    }
    Ok(Laid {
        tracks: head.tracks,
        vias: Vec::new(),
    })
}
