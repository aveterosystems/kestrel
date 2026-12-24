//! Tracks that meet at an angle that a custom rule does not allow.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_track_angle.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Point, Track, TrackShape};
use ecad_rules::shape::{Core, Outline, Part};
use ecad_rules::{Constraint, Item, ItemId};

use super::{Check, Kind, Measured, Scene, item_of, items, never_near, out_of_range};

pub(super) const TRACK_ANGLE: Check = Check {
    kinds: &[Kind::TrackAngle],
    subjects: |scene| match scene.rules.has_custom(Constraint::TrackAngle) {
        true => items(scene, |_, item| matches!(item, Item::Track(_))),
        false => Vec::new(),
    },
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item @ Item::Track(track))) = item_of(scene, subject) else {
            return;
        };
        let own = scene.rules.outline(item, track.layer);
        for near in scene.layer(track.layer).near(&own.bounds, 0) {
            // The first of the two in the board's lists looks at both.
            let Some(with @ Item::Track(other)) = scene.item(near.id).filter(|_| near.id > id) else {
                continue;
            };
            let Some((at, degrees)) = angle(track, other).filter(|_| track.net == other.net) else {
                continue;
            };
            if is_in_pad(scene, track, at) {
                continue;
            }
            let asked = scene
                .rules
                .ask(Constraint::TrackAngle, item, Some(with), Some(track.layer));
            let found = Measured::one(degrees);
            let finding = out_of_range(Kind::TrackAngle, vec![id, near.id], at, &asked, found);
            out.extend(finding.map(|f| f.on(track.layer)));
        }
    },
};

/// Where two straight tracks meet, and the angle between them in degrees. Where one passes the end
/// of the other, the sharper of the two angles counts.
fn angle(a: &Track, b: &Track) -> Option<(Point, f64)> {
    let ends = |t: &Track| match t.shape {
        TrackShape::Line { start, end } if start != end => Some((start, end)),
        _ => None,
    };
    let (a, b) = (ends(a)?, ends(b)?);
    let line = |(start, end)| Outline::new(vec![Part::new(Core::Line(start, end), 0.0)]);
    let at = line(a).nearest(&line(b), 1.0)?.from;
    let mut passes = false;
    let mut away = |(start, end): (Point, Point)| {
        passes |= at != start && at != end;
        let from = if at == end { start - end } else { end - start };
        (from.y as f64).atan2(from.x as f64)
    };
    let turn = (away(a) - away(b)).to_degrees().rem_euclid(360.0);
    let turn = turn.min(360.0 - turn);
    Some((at, if passes && turn > 90.0 { turn - 90.0 } else { turn }))
}

fn is_in_pad(scene: &Scene, track: &Track, at: Point) -> bool {
    let place = ecad_model::Rect::around([at]);
    let mut near = scene.layer(track.layer).near(&place, 0);
    near.any(|entry| matches!(entry.id, ItemId::Pad(..)) && entry.outline.contains(at))
}
