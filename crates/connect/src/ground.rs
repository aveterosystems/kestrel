//! Which copper layers are the ground of a board: the ones that its currents go back in.

use std::collections::BTreeSet;

use ecad_model::{Board, LayerId, LayerKind, NetId, Nm, Point, Rect, Track, TrackShape, Zone};
use ecad_nets::is_ground;

use crate::solid;

/// A layer holds ground when areas of it lie over at least this share of the board. The check of return paths takes
/// the same share for a plane.
const COVERED: f64 = 0.5;

/// The layers that serve as ground, from top to bottom: none, one, or several on a board of many layers.
///
/// On two layers it is the one that has ground over most of the board and the least other copper. That is usually the
/// one without the parts, even if both have a ground area. On more it is every inner layer that is mostly ground.
/// One with more track than the layers have on average is a signal layer that was filled up, and only counts where
/// there is no better.
///
/// It goes by the outlines of the areas, so it can be asked before anything is routed or filled.
pub fn ground_layers(board: &Board) -> Vec<LayerId> {
    let least = COVERED * board_area(board);
    let copper: Vec<LayerId> = board.copper().collect();
    let has_ground = |layer: &LayerId| least > 0.0 && areas(board, *layer, true) >= least;
    let grounded: Vec<LayerId> = copper.iter().copied().filter(has_ground).collect();
    let average = copper.iter().map(|&layer| track_on(board, layer)).sum::<f64>() / copper.len().max(1) as f64;
    let is_plane = |layer: &LayerId| {
        let is_inner = Some(layer) != copper.first() && Some(layer) != copper.last();
        is_inner && track_on(board, *layer) <= average
    };
    let planes: Vec<LayerId> = grounded.iter().copied().filter(is_plane).collect();
    if !planes.is_empty() {
        return planes;
    }
    // Of two alike it is the lower one, as parts go on top.
    let other = |layer: &LayerId| other_copper(board, *layer);
    let best = grounded.iter().rev().min_by(|a, b| other(a).total_cmp(&other(b)));
    best.copied().into_iter().collect()
}

/// The ground nets with an area on one of these layers.
pub fn grounds_on(board: &Board, layers: &[LayerId]) -> BTreeSet<NetId> {
    let is_there = |zone: &Zone| zone.keepout.is_none() && layers.iter().any(|&layer| zone.layers.contains(layer));
    let nets = board.zones.iter().filter(|zone| is_there(zone)).map(|zone| zone.net);
    nets.filter(|&net| is_ground(name(board, net))).collect()
}

/// What the outlines of the copper areas on a layer add up to, of grounds or of all other nets.
fn areas(board: &Board, layer: LayerId, of_ground: bool) -> f64 {
    let in_parts = board.footprints.iter().flat_map(|part| &part.zones);
    let zones = board.zones.iter().chain(in_parts).map(|zone| &**zone);
    let is_wanted = |zone: &&Zone| {
        let is_copper = zone.keepout.is_none() && !zone.teardrop && zone.layers.contains(layer);
        is_copper && is_ground(name(board, zone.net)) == of_ground
    };
    zones.filter(is_wanted).map(outlined).sum()
}

fn outlined(zone: &Zone) -> f64 {
    let mut rings = zone.outline.iter().map(|ring| area(ring));
    let outside = rings.next().unwrap_or(0.0);
    outside - rings.sum::<f64>()
}

fn area(ring: &[Point]) -> f64 {
    let ends = ring.iter().zip(ring.iter().cycle().skip(1));
    let twice: f64 = ends
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum();
    twice.abs() / 2.0
}

/// The copper on a layer that is not ground: tracks, pads and areas.
fn other_copper(board: &Board, layer: LayerId) -> f64 {
    let tracks = other_tracks(board, layer).map(|track| track_length(track) * track.width as f64);
    let pads = board.footprints.iter().flat_map(|part| &part.pads);
    let pads = pads.filter(|pad| pad.layers.contains(layer) && !is_ground(name(board, pad.net)));
    let pads: f64 = pads
        .map(|pad| pad.on(layer).size)
        .map(|(w, h)| w as f64 * h as f64)
        .sum();
    tracks.sum::<f64>() + pads + areas(board, layer, false)
}

fn track_on(board: &Board, layer: LayerId) -> f64 {
    other_tracks(board, layer).map(track_length).sum()
}

fn other_tracks(board: &Board, layer: LayerId) -> impl Iterator<Item = &Track> {
    let on_layer = board.tracks.iter().filter(move |track| track.layer == layer);
    on_layer.filter(|track| !is_ground(name(board, track.net)))
}

fn name(board: &Board, net: NetId) -> &str {
    board.nets.get(net.0 as usize).map_or("", |net| &net.name)
}

fn track_length(track: &Track) -> f64 {
    match track.shape {
        TrackShape::Line { start, end } => start.distance(end),
        TrackShape::Arc(arc) => arc.length(),
    }
}

/// The area of the box round the board's edge, or round all copper areas when it has none.
fn board_area(board: &Board) -> f64 {
    let is_edge = |layer: LayerId| {
        let layer = board.layers.get(layer.0 as usize);
        layer.is_some_and(|layer| layer.kind == LayerKind::Edge)
    };
    let mut drawn = Vec::new();
    for shape in board.shapes.iter().filter(|shape| is_edge(shape.layer)) {
        solid::shape(shape, &Default::default(), &mut drawn);
    }
    for part in board.footprints.iter() {
        for shape in part.shapes.iter().filter(|shape| is_edge(shape.layer)) {
            solid::shape(shape, &part.place, &mut drawn);
        }
    }
    let mut bounds = drawn.iter().fold(Rect::EMPTY, |all, solid| all.union(solid.bounds));
    if bounds.is_empty() {
        let outlines = board.zones.iter().flat_map(|zone| zone.outline.iter().flatten());
        bounds = Rect::around(outlines.copied());
    }
    if bounds.is_empty() {
        return 0.0;
    }
    let side = |from: Nm, to: Nm| (to - from) as f64;
    side(bounds.min.x, bounds.max.x) * side(bounds.min.y, bounds.max.y)
}
