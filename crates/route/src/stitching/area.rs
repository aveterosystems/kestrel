//! The grid of places inside a copper area or a closed drawn shape where a whole via fits.

use std::collections::BTreeMap;

use ecad_edit::Item;
use ecad_model::{LayerId, NetId, Nm, Point, ShapeKind, ViaKind};

use super::{NoStitch, ViaRows};
use crate::route::drill;
use crate::teardrops::{circle, encloses, from_side};
use crate::world::World;

/// The places on a grid of the chosen pitch, centred on the area, and the net of the vias.
pub(super) fn places(world: &World, chosen: Item, options: &ViaRows) -> Result<(Vec<Point>, NetId), NoStitch> {
    let board = world.board();
    let (layers, own_net) = match chosen {
        Item::Zone(n) => {
            let zone = board.zones.get(n as usize).ok_or(NoStitch::NotAnArea)?;
            if zone.keepout.is_some() {
                return Err(NoStitch::NotAnArea);
            }
            (zone_layers(zone), Some(zone.net))
        }
        Item::Shape(n) => {
            let shape = board.shapes.get(n as usize).ok_or(NoStitch::NotAnArea)?;
            let net = Some(shape.net).filter(|&net| net != NetId::NONE);
            (vec![vec![shape_rings(&shape.kind).ok_or(NoStitch::NotAnArea)?]], net)
        }
        _ => return Err(NoStitch::NotAnArea),
    };
    if layers.iter().all(Vec::is_empty) {
        return Err(NoStitch::NotFilled);
    }
    let net = options
        .net
        .or(own_net)
        .filter(|&net| net != NetId::NONE)
        .ok_or(NoStitch::NoNet)?;
    let points = layers.iter().flatten().flatten().flatten();
    let radius = via_radius(world, net, points.clone().next().copied(), options);
    let fits = |p: Point| {
        layers
            .iter()
            .all(|areas| areas.iter().any(|rings| holds(rings, p, radius)))
    };
    Ok((grid(points, options.pitch).filter(|&p| fits(p)).collect(), net))
}

/// Rings, of which one inside another is a hole.
type Area = Vec<Vec<Point>>;

/// The copper of a zone, its pieces for each layer it is filled on.
fn zone_layers(zone: &ecad_model::Zone) -> Vec<Vec<Area>> {
    let mut layers: BTreeMap<LayerId, Vec<Area>> = BTreeMap::new();
    for fill in &zone.fills {
        layers.entry(fill.layer).or_default().push(vec![fill.outline.clone()]);
    }
    layers.into_values().collect()
}

/// The rings of a closed shape. A ring inside another is a hole, as whether a place is inside counts crossings.
fn shape_rings(kind: &ShapeKind) -> Option<Area> {
    match kind {
        // shortcut: rounded corners are taken as square, so a via may reach past one; round them when it matters.
        ShapeKind::Rect { a, b, .. } => Some(vec![vec![*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)]]),
        ShapeKind::Circle { centre, radius } => Some(vec![circle(*centre, *radius as f64)]),
        ShapeKind::Polygon(rings) => Some(rings.clone()),
        _ => None,
    }
}

/// Whether a via of this radius at `p` lies wholly inside the rings.
fn holds(rings: &[Vec<Point>], p: Point, radius: Nm) -> bool {
    let crossings = rings.iter().filter(|ring| encloses(ring, p)).count();
    crossings % 2 == 1 && rings.iter().all(|ring| from_side(ring, p) >= radius as f64)
}

fn via_radius(world: &World, net: NetId, at: Option<Point>, options: &ViaRows) -> Nm {
    let span = (LayerId(0), LayerId(0));
    let at = at.unwrap_or_default();
    options.size.map_or_else(
        || drill(world, net, at, ViaKind::Through, span, None).size,
        |(size, _)| size,
    ) / 2
}

/// Places of a square grid over the box of the points, with the space left over shared on both sides.
fn grid<'a>(points: impl Iterator<Item = &'a Point>, pitch: Nm) -> impl Iterator<Item = Point> {
    let pitch = pitch.max(1);
    let (mut low, mut high) = (Point::new(i64::MAX, i64::MAX), Point::new(i64::MIN, i64::MIN));
    for p in points {
        (low.x, low.y, high.x, high.y) = (low.x.min(p.x), low.y.min(p.y), high.x.max(p.x), high.y.max(p.y));
    }
    let start = |low: i64, high: i64| low.saturating_add(high.saturating_sub(low).rem_euclid(pitch) / 2);
    let (x0, y0) = (start(low.x, high.x), start(low.y, high.y));
    let across = |low: i64, high: i64| if high < low { 0 } else { (high - low) / pitch + 1 };
    let (columns, rows) = (across(x0, high.x), across(y0, high.y));
    (0..rows).flat_map(move |j| (0..columns).map(move |i| Point::new(x0 + i * pitch, y0 + j * pitch)))
}
