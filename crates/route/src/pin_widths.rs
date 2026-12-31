//! Tracks that are wider than the pad they come to are as wide as the pad there, and get wide again a little way out.
//! So a supply leaves a fine pin at the width of the pin, and nothing sticks out beside it.

use std::sync::Arc;

use ecad_model::{Board, LayerId, NetId, Nm, Point, Track, TrackShape};
use ecad_rules::shape::Outline;
use ecad_rules::{ItemId, Rules};

/// So far from the edge of a pad a track gets wide again.
const PAST: Nm = 250_000;
/// How finely the edge of a pad is found.
const STEP: f64 = 10_000.0;

/// How much of a track from one of its ends is as narrow as a pad.
#[derive(Clone, Copy)]
struct Neck {
    long: f64,
    width: Nm,
}

/// A pad of one net on one layer.
struct Pin {
    net: NetId,
    layer: LayerId,
    outline: Outline,
    width: Nm,
}

/// The board with all its tracks from `first` on like that. `None` when they are already.
pub fn neck_to_pads(rules: &Rules, first: usize) -> Option<Board> {
    let board = rules.board();
    let new = board.tracks.get(first..)?;
    let pins = pins(rules, new);
    let mut necks: Vec<[Option<Neck>; 2]> = vec![[None; 2]; new.len()];
    for (n, track) in new.iter().enumerate() {
        let Some(ends) = ends(track) else { continue };
        for (which, at) in ends.into_iter().enumerate() {
            let is_it = |pin: &&Pin| pin.net == track.net && pin.layer == track.layer && pin.outline.contains(at);
            let Some(pin) = pins.iter().find(is_it).filter(|pin| pin.width < track.width) else {
                continue;
            };
            let long = to_edge(&pin.outline, at, ends[1 - which]) + PAST as f64;
            narrow(new, &mut necks, (n, which), Neck { long, width: pin.width });
        }
    }
    if necks.iter().flatten().all(Option::is_none) {
        return None;
    }
    let necked = new.iter().zip(&necks).flat_map(|(track, necks)| cut(track, *necks));
    let tracks: Vec<Track> = board.tracks[..first].iter().copied().chain(necked).collect();
    Some(Board {
        tracks: Arc::new(tracks),
        ..board.clone()
    })
}

fn ends(track: &Track) -> Option<[Point; 2]> {
    match track.shape {
        TrackShape::Line { start, end } => Some([start, end]),
        TrackShape::Arc(_) => None,
    }
}

/// The pads of the nets that have tracks here. Pairs have their width for the impedance.
fn pins(rules: &Rules, tracks: &[Track]) -> Vec<Pin> {
    let board = rules.board();
    let widest = |net: NetId| tracks.iter().filter(|t| t.net == net).map(|t| t.width).max();
    let least = board.limits.track_width.unwrap_or(0);
    let mut pins = Vec::new();
    for (n, part) in (0..).zip(board.footprints.iter()) {
        for (p, pad) in (0..).zip(&part.pads) {
            let is_fine = widest(pad.net).is_some_and(|width| pad.size.0.min(pad.size.1) < width);
            if pad.net == NetId::NONE || !is_fine || rules.is_side_by_side(pad.net) {
                continue;
            }
            let Some(item) = ItemId::Pad(n, p).find(board) else {
                continue;
            };
            pins.extend(
                board
                    .copper()
                    .filter(|layer| item.layers(board).contains(*layer))
                    .map(|layer| {
                        let size = pad.on(layer).size;
                        Pin {
                            net: pad.net,
                            layer,
                            outline: rules.outline(item, layer),
                            width: size.0.min(size.1).max(least),
                        }
                    }),
            );
        }
    }
    pins
}

/// How far it is from a place in a pad to its edge on the way to another.
fn to_edge(outline: &Outline, from: Point, to: Point) -> f64 {
    let whole = from.distance(to);
    let steps = (0..).map(|n| f64::from(n) * STEP).take_while(|&at| at < whole);
    steps
        .into_iter()
        .find(|&at| !outline.contains(on(from, to, at)))
        .unwrap_or(whole)
}

fn on(from: Point, to: Point, at: f64) -> Point {
    let share = at / from.distance(to).max(1.0);
    let part = |a: Nm, b: Nm| a + ((b - a) as f64 * share).round() as Nm;
    Point::new(part(from.x, to.x), part(from.y, to.y))
}

/// Notes a neck from one end of a track on, and what is left of it on the next track where this one is too short.
fn narrow(tracks: &[Track], necks: &mut [[Option<Neck>; 2]], (mut n, mut which): (usize, usize), mut neck: Neck) {
    // Each step uses up a track, so it ends.
    for _ in 0..tracks.len() {
        necks[n][which] = Some(neck);
        let Some(ends) = ends(&tracks[n]) else { return };
        neck.long -= ends[0].distance(ends[1]);
        if neck.long <= 0.0 {
            return;
        }
        let at = ends[1 - which];
        let meets = |other: usize| {
            let (one, other) = (&tracks[n], &tracks[other]);
            let end = self::ends(other)?.into_iter().position(|end| end == at)?;
            (one.net == other.net && one.layer == other.layer).then_some(end)
        };
        let others = (0..tracks.len()).filter(|&other| other != n);
        let next: Vec<(usize, usize)> = others.filter_map(|other| Some((other, meets(other)?))).collect();
        let [next] = next[..] else { return };
        (n, which) = next;
    }
}

/// A track with its necks. What would be wide for less than its own width stays narrow, as between a pin and the
/// capacitor right beside it.
fn cut(track: &Track, necks: [Option<Neck>; 2]) -> Vec<Track> {
    let with = |start: Point, end: Point, width: Nm| Track {
        shape: TrackShape::Line { start, end },
        width: width.min(track.width),
        ..*track
    };
    let (Some([start, end]), Some(narrowest)) = (ends(track), necks.iter().flatten().map(|neck| neck.width).min())
    else {
        return vec![*track];
    };
    let long = necks.map(|neck| neck.map_or(0.0, |neck| neck.long));
    let whole = start.distance(end);
    if whole - long[0] - long[1] < track.width as f64 {
        return vec![with(start, end, narrowest)];
    }
    let (from, to) = (on(start, end, long[0]), on(end, start, long[1]));
    let first = necks[0].map(|neck| with(start, from, neck.width));
    let last = necks[1].map(|neck| with(to, end, neck.width));
    first
        .into_iter()
        .chain([with(from, to, track.width)])
        .chain(last)
        .collect()
}

#[cfg(test)]
mod tests {
    use ecad_model::{Pad, mm};

    use super::*;
    use crate::sketch::{self, At};

    /// Tracks of 0.5 mm between pads of 0.25 mm by 1 mm, which stand upright.
    fn necked(tracks: &[(At, At)], pads: &[At]) -> Vec<(Point, Point, Nm)> {
        let mut board = sketch::board(2, 1);
        let pad = |&at: &At| Pad {
            shape: ecad_model::PadShape::Rect,
            size: (mm(0.25), mm(1.0)),
            ..sketch::pad(1, at)
        };
        board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads.iter().map(pad).collect()))]);
        let track = |&(start, end): &(At, At)| Track {
            width: mm(0.5),
            ..sketch::track(1, 0, start, end)
        };
        board.tracks = Arc::new(tracks.iter().map(track).collect());
        let rules = Rules::new(&board, &Default::default(), |_, _, _| Default::default());
        let board = neck_to_pads(&rules, 0).unwrap_or(board);
        let line = |track: &Track| ends(track).map(|[a, b]| (a, b, track.width));
        board.tracks.iter().filter_map(line).collect()
    }

    fn line(a: At, b: At, width: f64) -> (Point, Point, Nm) {
        (sketch::at(a), sketch::at(b), mm(width))
    }

    #[test]
    fn a_wide_track_leaves_a_fine_pin_at_its_width_and_gets_wide_again() {
        // The pad ends 0.5 mm from its middle, and the neck 0.25 mm further.
        let found = necked(&[((0.0, 0.0), (0.0, 5.0))], &[(0.0, 0.0)]);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].0, found[0].2), (sketch::at((0.0, 0.0)), mm(0.25)));
        assert!(
            (found[0].1.y - mm(0.75)).abs() <= 10_000 && found[0].1 == found[1].0,
            "{found:?}"
        );
        assert_eq!((found[1].1, found[1].2), (sketch::at((0.0, 5.0)), mm(0.5)));
    }

    #[test]
    fn a_neck_goes_on_round_a_corner_and_a_short_link_is_narrow_all_the_way() {
        let found = necked(&[((0.0, 0.0), (0.0, 0.6)), ((0.0, 0.6), (3.0, 0.6))], &[(0.0, 0.0)]);
        assert_eq!(found[0], line((0.0, 0.0), (0.0, 0.6), 0.25));
        assert_eq!(
            (found[1].0, found[1].2, found[2].2),
            (sketch::at((0.0, 0.6)), mm(0.25), mm(0.5))
        );
        let link = [((0.0, 0.0), (0.0, 1.9))];
        assert_eq!(
            necked(&link, &[(0.0, 0.0), (0.0, 1.9)]),
            [line((0.0, 0.0), (0.0, 1.9), 0.25)]
        );
    }

    #[test]
    fn a_track_that_is_no_wider_than_its_pad_stays() {
        let mut board = sketch::board(2, 1);
        board.footprints = Arc::new(vec![Arc::new(sketch::part(
            (0.0, 0.0),
            vec![sketch::pad(1, (0.0, 0.0))],
        ))]);
        board.tracks = Arc::new(vec![sketch::track(1, 0, (0.0, 0.0), (5.0, 0.0))]);
        let rules = Rules::new(&board, &Default::default(), |_, _, _| Default::default());
        assert!(neck_to_pads(&rules, 0).is_none());
    }
}
