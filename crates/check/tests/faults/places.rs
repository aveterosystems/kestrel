//! Copper on another net, across a track, or in an area that forbids it.

use std::sync::Arc;

use ecad_check::drc::{Checked, Kind};
use ecad_model::*;
use ecad_rules::{Constraint, Item, ItemId, Reason};

use super::{Fault, another_net, some_track, with_track};
use crate::dice::Dice;
use crate::judge;

/// Copper that joined its net and is now of another touches what it joined.
pub fn other_net(checked: &Checked, board: &Board, dice: &mut Dice) -> Option<Fault> {
    let (n, track) = some_track(board, dice)?;
    let own = judge::track(ItemId::Track(n as u32), &track);
    let is_joined = |other: &Track| {
        let other = judge::track(ItemId::Track(0), other);
        other.net == own.net && own.gap(&other, track.layer, 1.0).is_some_and(|gap| gap < -100.0)
    };
    let (other, with) = board
        .tracks
        .iter()
        .enumerate()
        .find(|(m, other)| *m != n && is_joined(other))?;
    let mut board = board.clone();
    let net = another_net(&board, track.net, dice)?;
    Arc::make_mut(&mut board.tracks)[n].net = net;
    let asked = checked.rules().ask(
        Constraint::Clearance,
        Item::Track(&board.tracks[n]),
        Some(Item::Track(with)),
        Some(track.layer),
    );
    (track.net != NetId::NONE && asked.min.is_none_or(|min| min >= 0)).then(|| Fault {
        board,
        kinds: vec![Kind::Short, Kind::TracksCrossing],
        items: vec![ItemId::Track(n as u32), ItemId::Track(other as u32)],
        is_wrong: true,
        words: format!("track {n} is now on another net than track {other}"),
    })
}

/// A short track over the middle of another, straight or bent.
pub fn crossing(_: &Checked, board: &Board, dice: &mut Dice) -> Option<Fault> {
    let (n, track) = some_track(board, dice)?;
    let middle = match track.shape {
        TrackShape::Line { start, end } => Point::new((start.x + end.x) / 2, (start.y + end.y) / 2),
        TrackShape::Arc(arc) => arc.mid,
    };
    let away = dice.step(1_000_000);
    let (start, end) = (middle + away, middle - away);
    let turned = Point::new(away.y / 4, -away.x / 4);
    let shape = match dice.below(2) {
        0 => TrackShape::Line { start, end },
        _ => TrackShape::Arc(Arc3 {
            start,
            mid: middle,
            end: end + turned,
        }),
    };
    let net = another_net(board, track.net, dice)?;
    let (board, id) = with_track(board, Track { shape, net, ..track });
    Some(Fault {
        board,
        kinds: vec![Kind::Short, Kind::TracksCrossing],
        items: vec![ItemId::Track(n as u32), id],
        is_wrong: true,
        words: format!("a track across track {n}"),
    })
}

/// A short track from a corner of an area where no track may be to the next but one.
pub fn forbidden(checked: &Checked, board: &Board, dice: &mut Dice) -> Option<Fault> {
    let areas = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
    let areas: Vec<_> = areas.filter(|zone| zone.keepout.is_some_and(|k| k.tracks)).collect();
    let area = areas.get(dice.below(areas.len()))?;
    let layer = board.copper().find(|&layer| area.layers.contains(layer))?;
    let ring = area.outline.first().filter(|ring| ring.len() > 2)?;
    let first = dice.below(ring.len());
    let [start, end] = [ring[first], ring[(first + 1) % ring.len()]];
    let shape = TrackShape::Line { start, end };
    let track = Track {
        shape,
        width: 200_000,
        layer,
        net: another_net(board, NetId::NONE, dice)?,
        locked: false,
        src: None,
    };
    let (board, id) = with_track(board, track);
    // A rule of the project's own may allow it after all.
    let answer = checked.rules().forbidden(Item::Track(&track));
    let is_allowed = answer.is_some_and(|answer| matches!(answer.reason, Reason::Rule(_)));
    (start != end && !is_allowed).then(|| Fault {
        board,
        kinds: vec![Kind::NotAllowed],
        items: vec![id],
        is_wrong: true,
        words: format!("a track along {start:?} of an area that forbids it"),
    })
}
