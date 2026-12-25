//! Copper laid just too near other copper, the edge or a hole, and just far enough.
//!
//! How near is told by the slow judge, and only how much is asked for by the rules.

use std::sync::Arc;

use ecad_check::drc::{Checked, Kind};
use ecad_model::*;
use ecad_rules::{Constraint, Item, ItemId, Reason};

use super::{Fault, another_net, some_track, with_track};
use crate::dice::Dice;
use crate::judge::gaps::is_free;
use crate::judge::{self, Piece};

/// How much nearer than asked, in nanometres. The checks allow 500 as KiCad does, and the judge may be 45 off.
const NEARER: [f64; 7] = [-10_000.0, -1_000.0, 0.0, 400.0, 600.0, 1_000.0, 20_000.0];

fn moved(track: &Track, by: Point) -> Track {
    let shape = match track.shape {
        TrackShape::Line { start, end } => TrackShape::Line {
            start: start + by,
            end: end + by,
        },
        TrackShape::Arc(arc) => TrackShape::Arc(Arc3 {
            start: arc.start + by,
            mid: arc.mid + by,
            end: arc.end + by,
        }),
    };
    Track { shape, ..*track }
}

/// A short track round the origin, straight or bent.
fn short_track(like: &Track, net: NetId, dice: &mut Dice) -> Track {
    let end = dice.step(500_000);
    let shape = match dice.below(2) {
        0 => TrackShape::Line { start: -end, end },
        _ => TrackShape::Arc(Arc3 {
            start: -end,
            mid: Point::new(end.y / 2, -end.x / 2),
            end,
        }),
    };
    Track { shape, net, ..*like }
}

/// The place on the way from `from` along a random line where `gap` is `wanted`, to a nanometre.
fn place_at(from: Point, wanted: f64, gap: impl Fn(Point) -> f64, dice: &mut Dice) -> Option<Point> {
    let far = 5_000_000.0 + wanted;
    let (sin, cos) = (dice.below(360_000) as f64 / 1000.0).to_radians().sin_cos();
    let at = |away: f64| from + Point::new((cos * away).round() as Nm, (sin * away).round() as Nm);
    let (mut near, mut out) = (0.0, far);
    if gap(at(near)) > wanted || gap(at(out)) < wanted {
        return None;
    }
    while out - near > 0.5 {
        let middle = (near + out) / 2.0;
        match gap(at(middle)) < wanted {
            true => near = middle,
            false => out = middle,
        }
    }
    Some(at(out)).filter(|&at| (gap(at) - wanted).abs() < 3.0)
}

pub fn near_copper(checked: &Checked, board: &Board, dice: &mut Dice) -> Option<Fault> {
    let (_, like) = some_track(board, dice)?;
    let target = target(board, like.layer, dice)?;
    let net = match dice.below(8) {
        0 => NetId::NONE,
        _ => another_net(board, target.net, dice)?,
    };
    let mover = short_track(&like, net, dice);
    let from = target.middle(dice);
    let new = moved(&mover, from);
    let asked = checked.rules().ask(
        Constraint::Clearance,
        Item::Track(&new),
        target.id.find(board),
        Some(like.layer),
    );
    let may_touch = asked.reason == Reason::NetTie || is_free(checked.rules(), target.id.find(board)?);
    if may_touch || asked.min? <= 1_000 {
        return None;
    }
    let nearer = NEARER[dice.below(NEARER.len())];
    let limit = 10_000_000.0;
    let gap = |at: Point| {
        let piece = judge::track(ItemId::Track(0), &moved(&mover, at));
        piece.gap(&target, like.layer, limit).unwrap_or(limit)
    };
    let at = place_at(from, asked.least() as f64 - nearer, gap, dice)?;
    let new = moved(&mover, at);
    let same = checked.rules().ask(
        Constraint::Clearance,
        Item::Track(&new),
        target.id.find(board),
        Some(like.layer),
    );
    let physical = checked.rules().ask(
        Constraint::PhysicalClearance,
        Item::Track(&new),
        target.id.find(board),
        Some(like.layer),
    );
    // Another piece of the same area may be nearer than the one that was picked.
    let is_known = nearer > 500.0 || !matches!(target.id, ItemId::Zone(_));
    // The track may also run into another piece of the same area, and that is told instead.
    let kinds = match target.id {
        ItemId::Zone(_) => vec![Kind::Clearance, Kind::Short],
        _ => vec![Kind::Clearance],
    };
    let (board, id) = with_track(board, new);
    (same.min == asked.min && physical.min.is_none() && is_known).then(|| Fault {
        board,
        kinds,
        items: vec![id, target.id],
        is_wrong: nearer > 500.0,
        words: format!("a track at {at:?} is {nearer} nm nearer to {:?} than asked", target.id),
    })
}

/// A track, via, pad or filled piece on a layer.
fn target(board: &Board, layer: LayerId, dice: &mut Dice) -> Option<Piece> {
    let copper: LayerSet = board.copper().collect();
    let is_there = |piece: &Piece| piece.layers.contains(layer) && piece.net != NetId::NONE;
    let found = |_| match dice.below(4) {
        0 => some_track(board, dice).map(|(n, track)| judge::track(ItemId::Track(n as u32), &track)),
        1 => {
            let n = dice.below(board.vias.len());
            Some(judge::via(ItemId::Via(n as u32), board.vias.get(n)?))
        }
        2 => {
            let n = dice.below(board.zones.len());
            let fills = board.zones.get(n).map(|_| judge::fills(board, n))?;
            fills.into_iter().find(|fill| fill.layers.contains(layer))
        }
        _ => {
            let f = dice.below(board.footprints.len());
            let footprint = board.footprints.get(f)?;
            let n = dice.below(footprint.pads.len());
            judge::pad(
                ItemId::Pad(f as u32, n as u32),
                footprint,
                footprint.pads.get(n)?,
                copper,
            )
        }
    };
    (0..20).filter_map(found).find(is_there)
}

pub fn near_edge(checked: &Checked, board: &Board, dice: &mut Dice) -> Option<Fault> {
    let (_, like) = some_track(board, dice)?;
    let is_edge = |shape: &Shape| {
        let layer = board.layers.get(shape.layer.0 as usize);
        layer.is_some_and(|layer| layer.kind == LayerKind::Edge)
    };
    let edges: Vec<usize> = (0..board.shapes.len()).filter(|&n| is_edge(&board.shapes[n])).collect();
    let n = *edges.get(dice.below(edges.len()))?;
    let id = ItemId::Shape(n as u32);
    // Only the middle of the drawn line is the edge.
    let line = Shape {
        width: 0,
        fill: Fill::None,
        ..board.shapes[n].clone()
    };
    let edge = judge::shape(id, &line);
    let mover = short_track(&like, like.net, dice);
    let from = edge.middle(dice);
    let new = moved(&mover, from);
    let rules = checked.rules();
    let asked = rules.ask(
        Constraint::EdgeClearance,
        id.find(board)?,
        Some(Item::Track(&new)),
        None,
    );
    let nearer = NEARER[dice.below(NEARER.len())];
    let limit = 10_000_000.0;
    let gap = |at: Point| {
        let piece = judge::track(ItemId::Track(0), &moved(&mover, at));
        piece.gap_anywhere(&edge, limit).unwrap_or(limit)
    };
    if asked.min? <= 1_000 {
        return None;
    }
    let at = place_at(from, asked.least() as f64 - nearer, gap, dice)?;
    let new = moved(&mover, at);
    let same = rules.ask(
        Constraint::EdgeClearance,
        id.find(board)?,
        Some(Item::Track(&new)),
        None,
    );
    let (board, track) = with_track(board, new);
    // It names the nearest edge, which may be another one, and then nothing is known of a track far enough.
    (same.min == asked.min && nearer > 500.0).then(|| Fault {
        board,
        kinds: vec![Kind::EdgeClearance],
        items: vec![track],
        is_wrong: true,
        words: format!("a track at {at:?} is {nearer} nm nearer to edge {n} than asked"),
    })
}

/// A second via beside one, so that the walls of their holes are too near.
pub fn near_holes(checked: &Checked, board: &Board, dice: &mut Dice) -> Option<Fault> {
    let n = dice.below(board.vias.len());
    let via = *board.vias.get(n)?;
    let rules = checked.rules();
    let asked = rules.ask(Constraint::HoleToHole, Item::Via(&via), Some(Item::Via(&via)), None);
    let nearer = NEARER[dice.below(NEARER.len())];
    let wanted = asked.least() as f64 - nearer;
    if via.kind == ViaKind::Micro || asked.min? <= 1_000 || wanted <= 0.0 {
        return None;
    }
    let gap = |at: Point| at.distance(via.at) - via.drill as f64;
    let at = place_at(via.at, wanted, gap, dice)?;
    let mut board = board.clone();
    let vias = Arc::make_mut(&mut board.vias);
    vias.push(Via { at, ..via });
    let new = ItemId::Via(vias.len() as u32 - 1);
    Some(Fault {
        board,
        kinds: vec![Kind::HoleToHole],
        items: vec![ItemId::Via(n as u32), new],
        is_wrong: nearer > 500.0,
        words: format!("a via at {at:?} has its hole {nearer} nm nearer to that of via {n} than asked"),
    })
}
