//! Pads, vias and small drawn copper: each is one place, as a wave is across it before the edge has moved.

use ecad_model::{Board, Fill, Footprint, LayerId, NetId, PadKind, Point, Rect, Shape, ShapeKind, Side};

use super::strands::from_line;
use crate::copper::{pad, pad_centre, shape, via_pad};

/// Drawn copper that is larger than this, in nanometres, is not one place. A wave needs about 20 ps to cross it, and the
/// quickest edge that is followed rises in 25.
const LARGEST: i64 = 3_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum What {
    /// Places in [`Board::footprints`] and in the pads of that part.
    Pad(usize, usize),
    Via,
    Drawn,
}

/// Copper of one net that joins whatever touches it.
pub(super) struct Island {
    pub what: What,
    pub middle: Point,
    /// The layer that the pin of a part comes in on. Only a pad has one.
    pub pin: Option<LayerId>,
    /// Its outlines on each layer, from the top.
    pub copper: Vec<(LayerId, Vec<Vec<Point>>)>,
}

impl Island {
    /// How far off its copper on a layer a point is, and nothing inside it.
    pub fn from(&self, layer: LayerId, point: Point) -> f64 {
        let on_layer = self.copper.iter().filter(|c| c.0 == layer).flat_map(|c| &c.1);
        on_layer
            .map(|ring| from_ring(point, ring))
            .fold(f64::INFINITY, f64::min)
    }

    pub fn is_on(&self, layer: LayerId) -> bool {
        self.copper.iter().any(|c| c.0 == layer)
    }

    pub fn bounds(&self) -> Rect {
        Rect::around(self.copper.iter().flat_map(|c| &c.1).flatten().copied())
    }

    /// The first layer on which its copper touches that of another.
    pub fn touches(&self, other: &Self) -> Option<LayerId> {
        let on = |(layer, rings): &(LayerId, Vec<Vec<Point>>)| {
            let ours = rings.iter().flatten().any(|p| other.from(*layer, *p) <= 0.0);
            let theirs = other
                .copper
                .iter()
                .filter(|c| c.0 == *layer)
                .flat_map(|c| &c.1)
                .flatten();
            (ours || theirs.into_iter().any(|p| self.from(*layer, *p) <= 0.0)).then_some(*layer)
        };
        self.copper.iter().find_map(on)
    }
}

/// Every pad, via and piece of drawn copper of a net. `None` if some of that is no place but an area.
pub(super) fn islands(board: &Board, net: NetId) -> Option<Vec<Island>> {
    let zones = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
    if zones
        .into_iter()
        .any(|z| z.net == net && z.keepout.is_none() && !z.teardrop)
    {
        return None;
    }
    let copper: Vec<LayerId> = board.copper().collect();
    let vias = board.vias.iter().filter(|v| v.net == net).map(|via| Island {
        what: What::Via,
        middle: via.at,
        pin: None,
        // A track that ends on a via is joined to its barrel, with a pad on that layer or without.
        copper: copper
            .iter()
            .filter(|l| (via.span.0.0..=via.span.1.0).contains(&l.0))
            .map(|&layer| (layer, vec![via_pad(via, layer)]))
            .collect(),
    });
    let mut out: Vec<Island> = vias.collect();
    for (number, part) in board.footprints.iter().enumerate() {
        let mut own: Vec<Island> = pads(part, number, &copper, net).collect();
        let near = part.shapes.iter().filter_map(|s| drawn(s, &copper, net, Some(part)));
        let near: Vec<Island> = near
            .filter(|d| own.iter().any(|pad| pad.touches(d).is_some()))
            .collect();
        own.extend(near);
        out.extend(own);
    }
    out.extend(
        board
            .shapes
            .iter()
            .filter(|s| s.net == net)
            .filter_map(|s| drawn(s, &copper, net, None)),
    );
    let is_large = |island: &Island| {
        let bounds = island.bounds();
        let size = (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y);
        island.what == What::Drawn && size > LARGEST
    };
    (!out.iter().any(is_large)).then_some(out)
}

fn pads<'a>(
    part: &'a Footprint,
    number: usize,
    copper: &'a [LayerId],
    net: NetId,
) -> impl Iterator<Item = Island> + 'a {
    let ours = part.pads.iter().enumerate();
    let ours = ours.filter(move |(_, p)| p.net == net && p.kind != PadKind::Unplated);
    ours.filter_map(move |(at, one)| {
        let on: Vec<LayerId> = copper.iter().copied().filter(|&l| one.layers.contains(l)).collect();
        let outlines = |&layer: &LayerId| {
            let mut rings = vec![];
            pad(part, &one.on(layer), &mut rings);
            (layer, rings)
        };
        Some(Island {
            what: What::Pad(number, at),
            middle: pad_centre(part, one),
            // A pin goes into its hole from the side that the part is on.
            pin: Some(if part.side == Side::Bottom {
                *on.last()?
            } else {
                *on.first()?
            }),
            copper: on.iter().map(outlines).collect(),
        })
    })
}

/// Copper drawn in a part has no net of its own in most files.
fn drawn(what: &Shape, copper: &[LayerId], net: NetId, part: Option<&Footprint>) -> Option<Island> {
    let is_ours = what.net == net || part.is_some() && what.net == NetId::NONE;
    if !is_ours || !copper.contains(&what.layer) {
        return None;
    }
    let mut rings = vec![];
    // A line without a width is no copper, but a filled outline without one is.
    let is_filled = what.fill == Fill::Solid && !matches!(what.kind, ShapeKind::Line { .. });
    if what.width > 0 || is_filled {
        shape(what, &mut rings);
    }
    if let Some(part) = part {
        rings.iter_mut().flatten().for_each(|p| *p = part.place.apply(*p));
    }
    let bounds = Rect::around(rings.iter().flatten().copied());
    (!bounds.is_empty()).then(|| Island {
        what: What::Drawn,
        middle: Point::new(bounds.min.x.midpoint(bounds.max.x), bounds.min.y.midpoint(bounds.max.y)),
        pin: None,
        copper: vec![(what.layer, rings)],
    })
}

/// How far a point is from a closed outline, and nothing inside it.
fn from_ring(point: Point, ring: &[Point]) -> f64 {
    let sides = || ring.iter().zip(ring.iter().cycle().skip(1));
    let crosses = |(a, b): &(&Point, &Point)| {
        (a.y > point.y) != (b.y > point.y) && {
            let at = a.x as f64 + (point.y - a.y) as f64 * (b.x - a.x) as f64 / (b.y - a.y) as f64;
            (point.x as f64) < at
        }
    };
    if sides().filter(crosses).count() % 2 == 1 {
        return 0.0;
    }
    sides()
        .map(|(a, b)| from_line(point, *a, *b).1)
        .fold(f64::INFINITY, f64::min)
}
