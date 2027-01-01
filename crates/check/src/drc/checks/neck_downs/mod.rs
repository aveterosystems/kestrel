//! The narrower tracks that a net may have close to its pads: how far each runs from the edge of a pad, and those that
//! lead to no pad. KiCad has no such check.
//!
//! - `ways`: how the narrow tracks of a net hang together, and how far each place on them is from a pad

mod ways;

use ecad_model::{NeckDown, NetId, Nm, Point, Track};
use ecad_rules::{Answer, Constraint, Item, ItemId};

use super::{Check, Finding, Kind, Limit, Scene, Subject, TOLERANCE, never_near, track_size};
use ways::{Farthest, Piece, Ways};

/// How closely the pieces of an arc follow it.
const ARC: Nm = 1_000;

pub(super) const NECK_DOWNS: Check = Check {
    kinds: &[Kind::NeckDownLength, Kind::TrackWidth],
    subjects: |scene| {
        let has_any = scene.board.necks().next().is_some();
        let nets = 1..if has_any { scene.board.nets.len() as u32 } else { 1 };
        let has_own = |net: &NetId| scene.board.neck_of(*net).is_some();
        nets.map(NetId).filter(has_own).map(Subject::Net).collect()
    },
    reach: never_near,
    run: |scene, subject, out| {
        let Subject::Net(net) = subject else { return };
        let Some(neck) = scene.board.neck_of(net) else { return };
        let narrow: Vec<Narrow> = scene.net(net).filter_map(|item| narrow(scene, neck, item)).collect();
        if narrow.is_empty() {
            return;
        }
        let mut ways = Ways::new(narrow.iter().flat_map(pieces).collect());
        for (id, item) in scene.net(net) {
            let is_pad = matches!(item, Item::Pad(..));
            if is_pad || matches!(item, Item::Via(_)) {
                let outline = |layer| scene.layer(layer).of(id);
                ways.meet(id, is_pad, outline);
            }
        }
        let (longest, astray) = ways.measure();
        out.extend(longest.into_iter().filter_map(|far| too_long(neck, &far)));
        let leads_nowhere = |own: &&Narrow| astray.contains(&own.id);
        out.extend(narrow.iter().filter(leads_nowhere).map(|own| own.astray(neck)));
    },
};

/// Whether a track that is narrower than its net asks for is left to the check of neck-downs.
pub(super) fn is_neck(scene: &Scene, track: &Track) -> bool {
    scene
        .board
        .neck_of(track.net)
        .is_some_and(|neck| track.width >= neck.width)
}

struct Narrow<'a> {
    id: ItemId,
    track: &'a Track,
    asked: Answer,
}

/// A track that counts as part of a neck-down: too narrow for its net, or as narrow as its neck-downs are.
fn narrow<'a>(scene: &Scene, neck: &NeckDown, (id, item): (ItemId, Item<'a>)) -> Option<Narrow<'a>> {
    let Item::Track(track) = item else { return None };
    let asked = scene.rules.ask(Constraint::TrackWidth, item, None, Some(track.layer));
    let is_narrow = track.width == neck.width || (track.width > neck.width && track.width < asked.least());
    is_narrow.then_some(Narrow { id, track, asked })
}

fn pieces(own: &Narrow) -> Vec<Piece> {
    let track = own.track;
    let points = match track.shape {
        ecad_model::TrackShape::Line { start, end } => vec![start, end],
        ecad_model::TrackShape::Arc(arc) => arc.flatten(ARC),
    };
    let piece = |ends: &[Point]| Piece {
        track: own.id,
        layer: track.layer,
        ends: [ends[0], ends[1]],
        half: track.width as f64 / 2.0,
    };
    points.windows(2).map(piece).collect()
}

fn too_long(neck: &NeckDown, far: &Farthest) -> Option<Finding> {
    let is_over = far.distance > neck.longest.saturating_add(TOLERANCE) as f64;
    is_over.then(|| {
        Finding::new(Kind::NeckDownLength, [far.track, far.pad], far.at)
            .on(far.layer)
            .measured(Limit::AtMost(neck.longest), far.distance)
    })
}

impl Narrow<'_> {
    /// The finding for one that no pad is at the end of.
    fn astray(&self, neck: &NeckDown) -> Finding {
        let (track, at) = (self.track, track_size::middle(self.track));
        let least = self.asked.least();
        let finding = match track.width < least {
            true => Finding::new(Kind::TrackWidth, [self.id], at)
                .because(&self.asked)
                .measured(Limit::AtLeast(least), track.width as f64),
            false => Finding::new(Kind::NeckDownLength, [self.id], at)
                .measured(Limit::AtMost(neck.longest), track_size::length(track)),
        };
        finding.on(track.layer).noting("not at a pad")
    }
}
