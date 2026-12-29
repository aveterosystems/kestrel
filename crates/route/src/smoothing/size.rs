//! How many corners the tracks of some nets have, and how long they are.

use std::collections::{BTreeSet, HashMap};

use ecad_model::{LayerId, NetId, Point, TrackShape};
use ecad_rules::ItemId;
use ecad_rules::shape::{Core, Outline, Part};

use crate::route::{Laid, only};
use crate::shape::Heading;
use crate::world::World;

/// Of tracks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// Places outside pads and vias where two straight tracks meet at an angle, and nothing else.
    pub corners: usize,
    /// Those of them that turn by a right angle or more.
    pub sharp: usize,
    /// In nanometres.
    pub length: f64,
}

impl Size {
    /// Of all tracks of these nets.
    pub(super) fn of(world: &World, nets: &BTreeSet<NetId>) -> Self {
        let tracks: Vec<_> = world
            .board()
            .tracks
            .iter()
            .filter(|track| nets.contains(&track.net))
            .copied()
            .collect();
        let mut ends: HashMap<(Point, LayerId, NetId), Vec<Option<Heading>>> = HashMap::new();
        for track in &tracks {
            let (a, b) = crate::route::ends(track);
            let is_line = matches!(track.shape, TrackShape::Line { .. }) && a != b;
            for (at, to) in [(a, b), (b, a)] {
                let away = is_line.then(|| Heading::of(at, to));
                ends.entry((at, track.layer, track.net)).or_default().push(away);
            }
        }
        let turns = ends.iter().filter_map(|(&(at, layer, _), ends)| match ends[..] {
            [Some(one), Some(other)] => Some((at, layer, 180.0 - one.turn(other))),
            _ => None,
        });
        let seen = turns.filter(|&(at, layer, turn)| turn > 1.0 && !is_on_pad(world, at, layer));
        let turns: Vec<f64> = seen.map(|(_, _, turn)| turn).collect();
        let laid = Laid {
            tracks,
            ..Laid::default()
        };
        Self {
            corners: turns.len(),
            sharp: turns.iter().filter(|&&turn| turn > 89.0).count(),
            length: laid.length(),
        }
    }
}

/// Whether a place is on a pad or a via, where nobody sees a corner.
pub(super) fn is_on_pad(world: &World, at: Point, layer: LayerId) -> bool {
    let place = Outline::new(vec![Part::new(Core::Point(at), 1.0)]);
    let mut near = world.near(at, at, 1, only(layer)).map(|thing| world.thing(thing));
    near.any(|thing| {
        let is_pad = matches!(thing.id, ItemId::Pad(..) | ItemId::Via(_));
        is_pad && thing.body(world.board()).copper.touches(&place)
    })
}
