//! Ground that has areas on the outer layers only. Tracks have to be there too, and may cut an area into islands that
//! nothing joins any more. Where that happens, the ground is routed like any other net, as if it had no areas, so that
//! the others leave it a way. Of its tracks only those stay that the areas don't make unnecessary.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_connect::{Connectivity, ItemId, ground_layers, grounds_on};
use ecad_model::{Board, NetId, Nm, Point, Track, TrackShape};

use crate::many::Watch;
use crate::many::board::now::Now;
use crate::many::board::whole::is_outside;
use crate::route::Laid;
use crate::world::World;

/// The grounds of a board that tracks may cut into islands: none if an inner layer serves as ground.
pub(in crate::many) fn grounds_outside(board: &Board) -> BTreeSet<NetId> {
    let layers = ground_layers(board);
    match layers.iter().all(|&layer| is_outside(board, layer)) {
        true => grounds_on(board, &layers),
        false => BTreeSet::new(),
    }
}

/// The board and what is laid without the tracks and vias of `grounds` that the areas make unnecessary. `None` when
/// there are none, or it was stopped.
pub(in crate::many) fn without_spare(
    world: &World,
    (now, laid): (&Now, &Laid),
    grounds: &BTreeSet<NetId>,
    watch: &Watch,
) -> Option<(Now, Laid)> {
    let (mut own, others): (Vec<Track>, _) = laid.tracks.iter().cloned().partition(|t| grounds.contains(&t.net));
    let before = own.len();
    let bare = Laid {
        tracks: others,
        ..laid.clone()
    };
    // With some of the tracks back the areas can only get larger, so what they join then stays joined.
    let filled = Now::new(world, &bare, watch)?.world;
    own.sort_by_key(|track| Reverse(length(track)));
    let mut n = 0;
    while n < own.len() {
        if watch.is_stopped() {
            return None;
        }
        let track = own.remove(n);
        if with(filled.board(), &own).missing_on(track.net) > now.joined.missing_on(track.net) {
            own.insert(n, track);
            n += 1;
        }
    }
    if own.len() == before {
        return None;
    }
    for n in 0..own.len() {
        shorten(filled.board(), &mut own, n);
    }
    let joined = with(filled.board(), &own);
    let mut kept = bare;
    // A via that led to nothing but such a track is of no use without it.
    let mut vias = world.board().vias.len()..;
    kept.vias.retain(|via| {
        let is_loose = vias.next().is_some_and(|n| joined.loose_end(ItemId::Via(n)).is_some());
        !(is_loose && grounds.contains(&via.net))
    });
    kept.tracks.extend(own);
    let next = Now::new(world, &kept, watch)?;
    let is_as_good = |&net: &NetId| next.joined.missing_on(net) <= now.joined.missing_on(net);
    grounds.iter().all(is_as_good).then_some((next, kept))
}

/// Takes back the end of a track that nothing meets any more, to where the track still joins as much.
fn shorten(board: &Board, tracks: &mut [Track], n: usize) {
    let joined = with(board, tracks);
    let (net, width) = (tracks[n].net, tracks[n].width as f64);
    let loose = joined.loose_end(ItemId::Track(board.tracks.len() + n));
    let (Some(loose), TrackShape::Line { start, end }) = (loose, tracks[n].shape) else {
        return;
    };
    let from = if loose == start { end } else { start };
    let whole = from.distance(loose);
    let way = loose - from;
    let mut to = |length: f64| {
        let part = |by: Nm| (by as f64 * length / whole).round() as Nm;
        tracks[n].shape = TrackShape::Line {
            start: from,
            end: from + Point::new(part(way.x), part(way.y)),
        };
        with(board, tracks).missing_on(net) <= joined.missing_on(net)
    };
    let (mut short, mut long) = (0.0, whole);
    while long - short > width / 4.0 {
        let middle = (short + long) / 2.0;
        if to(middle) {
            long = middle;
        } else {
            short = middle;
        }
    }
    // Its middle has to reach in as well, and not only its edge.
    to((long + width).min(whole));
}

fn with(board: &Board, tracks: &[Track]) -> Connectivity {
    Connectivity::new(&Board {
        tracks: Arc::new(board.tracks.iter().chain(tracks).cloned().collect()),
        ..board.clone()
    })
}

fn length(track: &Track) -> i64 {
    let alone = Laid {
        tracks: vec![*track],
        ..Laid::default()
    };
    alone.length() as i64
}

#[cfg(test)]
mod tests {
    use ecad_model::{DesignSettings, Layer, LayerKind, PadJoin, Side, Zone, mm};
    use ecad_rules::Rules;

    use super::*;
    use crate::sketch;

    /// 10 by 10 mm with ground over all of some of its layers and three ground pads on the first, one of them behind a
    /// track that cuts that layer in two.
    fn board(layers: u8, grounds: &[u8]) -> Board {
        let mut board = sketch::board(layers, 2);
        Arc::make_mut(&mut board.nets)[1].name = "GND".into();
        Arc::make_mut(&mut board.layers).push(Layer {
            name: "Edge.Cuts".into(),
            title: None,
            kind: LayerKind::Edge,
            side: Side::Inner,
        });
        let corners = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let sides = (0..4).map(|n| sketch::line(layers, 0, corners[n], corners[(n + 1) % 4]));
        board.shapes = sides.collect::<Vec<_>>().into();
        let area = |&layer: &u8| Zone {
            outline: vec![corners.map(sketch::at).to_vec()],
            clearance: mm(0.2),
            min_width: mm(0.2),
            join: PadJoin::Solid,
            ..sketch::zone(1, layer, &[])
        };
        board.zones = Arc::new(grounds.iter().map(area).map(Arc::new).collect());
        let pads = [(2.0, 2.0), (8.0, 2.0), (2.0, 8.0)].map(|place| sketch::pad(1, place));
        board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads.to_vec()))]);
        board.tracks = Arc::new(vec![sketch::track(2, 0, (0.0, 5.0), (10.0, 5.0))]);
        board
    }

    #[test]
    fn only_ground_without_an_inner_layer_can_be_cut_apart() {
        let ground = BTreeSet::from([NetId(1)]);
        assert_eq!(grounds_outside(&board(2, &[0, 1])), ground);
        assert_eq!(grounds_outside(&board(2, &[1])), ground);
        assert_eq!(grounds_outside(&board(4, &[0, 1])), BTreeSet::new());
        assert_eq!(grounds_outside(&board(2, &[])), BTreeSet::new());
    }

    #[test]
    fn a_track_that_an_area_makes_unnecessary_goes_and_one_over_a_cut_stays() {
        let board = board(2, &[0]);
        let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Default::default());
        let world = World::new(Arc::new(rules));
        let beside = sketch::track(1, 0, (2.0, 2.0), (8.0, 2.0));
        let over = sketch::track(1, 1, (2.0, 3.0), (2.0, 7.0));
        let vias = [3.0, 7.0].map(|y| sketch::via(1, (0, 1), (2.0, y))).to_vec();
        // On the other side nothing meets this one.
        let spare = sketch::via(1, (0, 1), (5.0, 2.0));
        let laid = Laid {
            tracks: vec![beside, over],
            vias: [vias.as_slice(), &[spare]].concat(),
        };
        let watch = Watch::default();
        let now = Now::new(&world, &laid, &watch).unwrap();
        let grounds = BTreeSet::from([NetId(1)]);
        let (next, kept) = without_spare(&world, (&now, &laid), &grounds, &watch).unwrap();
        assert_eq!((kept.tracks, &kept.vias), (vec![over], &vias));
        assert_eq!(next.joined.missing_on(NetId(1)), 0);
    }

    #[test]
    fn a_track_that_leads_on_past_what_it_joins_is_shortened() {
        let mut board = board(2, &[0, 1]);
        // On the other side ground is only a strip behind the cut.
        let strip = [(0.0, 6.0), (10.0, 6.0), (10.0, 7.0), (0.0, 7.0)];
        Arc::make_mut(&mut Arc::make_mut(&mut board.zones)[1]).outline = vec![strip.map(sketch::at).to_vec()];
        let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Default::default());
        let world = World::new(Arc::new(rules));
        let laid = Laid {
            tracks: vec![
                sketch::track(1, 0, (2.0, 2.0), (8.0, 2.0)),
                sketch::track(1, 1, (2.0, 3.0), (2.0, 9.0)),
            ],
            vias: [(2.0, 3.0), (5.0, 6.5)].map(|at| sketch::via(1, (0, 1), at)).to_vec(),
        };
        let watch = Watch::default();
        let now = Now::new(&world, &laid, &watch).unwrap();
        let grounds = BTreeSet::from([NetId(1)]);
        let (next, kept) = without_spare(&world, (&now, &laid), &grounds, &watch).unwrap();
        assert_eq!((kept.tracks.len(), next.joined.missing_on(NetId(1))), (1, 0));
        assert_eq!(next.joined.loose_end(ItemId::Track(1)), None);
        let TrackShape::Line { end, .. } = kept.tracks[0].shape else {
            panic!()
        };
        assert!((mm(6.0)..mm(7.0)).contains(&end.y), "{end:?}");
    }
}
