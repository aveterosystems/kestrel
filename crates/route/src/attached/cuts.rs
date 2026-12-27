//! What is left of a track of which a part is laid again.

use std::collections::BTreeMap;

use ecad_model::{Point, Track};

use super::tied::Tied;
use crate::own::part;
use crate::route::ends;
use crate::shape::on_leg;
use crate::world::World;

/// The tracks that go, and the pieces of them that come back.
pub(super) fn cut(world: &World, tied: &[Tied]) -> (Vec<u32>, Vec<Track>) {
    let mut cuts: BTreeMap<u32, Vec<(Point, Point)>> = BTreeMap::new();
    for arm in tied.iter().map(|tied| &tied.arm) {
        let Some((last, others)) = arm.gone.split_last() else {
            continue;
        };
        for &n in others {
            cuts.entry(n).or_default().push(ends(track(world, n)));
        }
        if let [.., before, end] = arm.path.points()[..] {
            let (a, b) = ends(track(world, *last));
            cuts.entry(*last).or_default().push((on_leg(before, a, b), end));
        }
    }
    let stays = cuts.iter().flat_map(|(&n, cuts)| pieces(track(world, n), cuts));
    let stays = stays.collect();
    (cuts.into_keys().collect(), stays)
}

fn track(world: &World, n: u32) -> &Track {
    &world.board().tracks[n as usize]
}

/// The pieces of a straight track between some cuts.
fn pieces(track: &Track, cuts: &[(Point, Point)]) -> Vec<Track> {
    let (start, end) = ends(track);
    let along = |p: &Point| p.distance(start);
    let in_order = |&(a, b): &(Point, Point)| if along(&a) <= along(&b) { (a, b) } else { (b, a) };
    let mut cuts: Vec<(Point, Point)> = cuts.iter().map(in_order).collect();
    cuts.sort_by(|a, b| along(&a.0).total_cmp(&along(&b.0)));
    let (mut at, mut pieces) = (start, Vec::new());
    for (a, b) in cuts {
        if along(&a) > along(&at) {
            pieces.extend(part(track, at, a).flatten());
        }
        if along(&b) > along(&at) {
            at = b;
        }
    }
    pieces.extend(part(track, at, end).flatten());
    pieces
}
