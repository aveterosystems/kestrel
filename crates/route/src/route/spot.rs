//! What is under the pointer that a route can start or end on, and where exactly.

use ecad_model::{LayerId, LayerSet, NetId, Nm, Pad, PadShape, Point, Track, TrackShape};
use ecad_rules::shape::{self, Core, Outline, Part};
use ecad_rules::{Item, ItemId};

use crate::search::PadEnd;
use crate::shape::{Heading, on_leg};
use crate::world::{Kind, World};

/// A place on copper.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub item: ItemId,
    /// The middle of a pad or via, a place on the middle line of a track, or the pointer on an area.
    pub at: Point,
    pub net: NetId,
    /// Where a track to that place is joined to it.
    pub layers: LayerSet,
    pub end: Option<PadEnd>,
}

/// What to look for.
#[derive(Clone, Copy)]
pub(crate) struct Look {
    pub at: Point,
    /// How far from the pointer a thing may be.
    pub reach: Nm,
    pub layers: LayerSet,
    /// Only things of this net.
    pub net: Option<NetId>,
}

/// The best thing to take: a pad before a via, a track, a drawing and an area, and then the nearest.
pub(crate) fn find(world: &World, look: Look) -> Option<Spot> {
    let around = Outline::new(vec![Part::new(Core::Point(look.at), 0.0)]);
    let near = world.near(look.at, look.at, look.reach, look.layers).filter_map(|n| {
        let thing = world.thing(n);
        let fits = thing.kind == Kind::Copper
            && thing.rings.0 & thing.joins.0 & look.layers.0 != 0
            && look.net.is_none_or(|net| net == thing.net);
        if !fits {
            return None;
        }
        let body = &thing.body(world.board()).copper;
        let distance = around.nearest(body, look.reach.max(1) as f64)?.distance;
        let (rank, spot) = spot(world, n, look.at)?;
        Some(((rank, distance, spot.at.distance(look.at)), spot))
    });
    let best = near.min_by(|((a, b, c), _), ((x, y, z), _)| a.cmp(x).then(b.total_cmp(y)).then(c.total_cmp(z)));
    best.map(|(_, spot)| spot).or_else(|| {
        let pour = world.pour_at(look.at, look.layers, look.net)?;
        Some(Spot {
            item: ItemId::Zone(pour.zone),
            at: look.at,
            net: pour.net,
            layers: std::iter::once(pour.layer).collect(),
            end: None,
        })
    })
}

/// What a via at a place would join, on any layer.
pub(crate) fn look_for(world: &World, at: Point, reach: Nm, net: Option<NetId>) -> Option<Spot> {
    let layers = world.copper();
    find(world, Look { at, reach, layers, net })
}

/// Where a thing is taken when the pointer is at `at`, and how much it is preferred.
fn spot(world: &World, n: u32, at: Point) -> Option<(u8, Spot)> {
    let thing = world.thing(n);
    let (rank, at, end) = match world.item(n)? {
        Item::Pad(f, p) => {
            let look = p.on(thing.rings.iter().next()?);
            (0, shape::pad_centre(&look, &f.place), long_axis(&look))
        }
        Item::Via(v) => (1, v.at, None),
        Item::Track(t) => (2, on_track(t, at), None),
        Item::Shape(..) => (3, at, None),
        _ => return None,
    };
    let spot = Spot {
        item: thing.id,
        at,
        net: thing.net,
        layers: thing.joins,
        end,
    };
    Some((rank, spot))
}

/// The end of a track if that is about as near as its width, or else the nearest place on its middle line.
pub(crate) fn on_track(track: &Track, at: Point) -> Point {
    let (start, end) = ends(track);
    let on = match track.shape {
        TrackShape::Line { start, end } => on_leg(at, start, end),
        TrackShape::Arc(arc) => {
            let place = Outline::new(vec![Part::new(Core::Point(at), 0.0)]);
            let bow = Outline::new(vec![Part::arc(arc, 0.0)]);
            // Nothing on the arc that is nearest is further away than its start.
            let limit = at.distance(arc.start) + 1.0;
            bow.nearest(&place, limit).map_or(arc.start, |near| near.from)
        }
    };
    let nearer = if on.distance(start) <= on.distance(end) {
        start
    } else {
        end
    };
    if on.distance(nearer) <= track.width as f64 {
        nearer
    } else {
        on
    }
}

pub(crate) fn ends(track: &Track) -> (Point, Point) {
    match track.shape {
        TrackShape::Line { start, end } => (start, end),
        TrackShape::Arc(arc) => (arc.start, arc.end),
    }
}

pub(crate) fn long_axis(pad: &Pad) -> Option<PadEnd> {
    let (w, h) = pad.size;
    let is_long = w.max(h) * 10 > w.min(h) * 13;
    if !is_long || matches!(pad.shape, PadShape::Circle | PadShape::Custom { .. }) {
        return None;
    }
    let angle = if w > h { pad.angle } else { pad.angle + 90.0 };
    Some(PadEnd {
        axis: Heading::of_angle(angle),
        is_square: false,
        half: (w.max(h) / 2, w.min(h) / 2),
    })
}

/// The ways that a track goes straight out of a pad: along it, or square to any side of one that is about as wide as
/// long.
pub(crate) fn straight_out(pad: &Pad) -> PadEnd {
    long_axis(pad).unwrap_or(PadEnd {
        axis: Heading::of_angle(if pad.shape == PadShape::Circle { 0.0 } else { pad.angle }),
        is_square: true,
        half: (pad.size.0 / 2, pad.size.1 / 2),
    })
}

pub(crate) fn only(layer: LayerId) -> LayerSet {
    std::iter::once(layer).collect()
}
