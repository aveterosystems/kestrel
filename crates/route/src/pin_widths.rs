//! Tracks that are wider than the pad they come to are as wide as the pad there, and get wide again a little way out.
//! So a supply leaves a fine pin at the width of the pin, and nothing sticks out beside it.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::{Board, LayerId, NetId, Nm, Pad, PadShape, Point, Track, TrackShape};
use ecad_rules::shape::Outline;
use ecad_rules::{ItemId, Rules};

/// So far from the edge of a pad a track gets wide again.
pub(crate) const PAST: Nm = 250_000;
/// How finely the edge of a pad is found.
const STEP: f64 = 10_000.0;

/// How much of a track from one of its ends is as narrow as a pad.
#[derive(Clone, Copy)]
struct Neck {
    long: f64,
    width: Nm,
}

/// What a track meets at one of its ends.
#[derive(Clone, Copy, Default)]
struct End {
    neck: Option<Neck>,
    /// How much of it is in a pad there.
    inside: f64,
}

/// A pad of one net on one layer.
struct Pin {
    net: NetId,
    layer: LayerId,
    outline: Outline,
    /// Its shorter side, or none for one with a shape of its own.
    side: Option<Nm>,
}

/// The board with all its tracks from `first` on like that. `None` when they are already.
pub fn neck_to_pads(rules: &Rules, first: usize) -> Option<Board> {
    let board = rules.board();
    let new = board.tracks.get(first..)?;
    let (pins, least) = (pins(rules, new), board.limits.track_width.unwrap_or(0));
    let mut met = vec![[End::default(); 2]; new.len()];
    for (n, track) in new.iter().enumerate() {
        let Some(ends) = ends(track) else { continue };
        for (which, at) in ends.into_iter().enumerate() {
            let is_it = |pin: &&Pin| pin.net == track.net && pin.layer == track.layer && pin.outline.contains(at);
            let Some(pin) = pins.iter().find(is_it) else {
                continue;
            };
            let inside = to_edge(&pin.outline, at, ends[1 - which]);
            met[n][which].inside = inside;
            let width = across((pin.side, &pin.outline), at, track.width).max(least);
            if width < track.width {
                let long = inside + PAST as f64;
                narrow(new, &mut met, (n, which), Neck { long, width });
            }
        }
    }
    if met.iter().flatten().all(|end| end.neck.is_none()) {
        return None;
    }
    let necked = new.iter().zip(&met).flat_map(|(track, met)| cut(track, *met));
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
    let nets: BTreeSet<NetId> = tracks.iter().map(|track| track.net).collect();
    let mut pins = Vec::new();
    for (n, part) in (0..).zip(board.footprints.iter()) {
        for (p, pad) in (0..).zip(&part.pads) {
            if pad.net == NetId::NONE || !nets.contains(&pad.net) || rules.is_side_by_side(pad.net) {
                continue;
            }
            let Some(item) = ItemId::Pad(n, p).find(board) else {
                continue;
            };
            pins.extend(
                board
                    .copper()
                    .filter(|layer| item.layers(board).contains(*layer))
                    .map(|layer| Pin {
                        net: pad.net,
                        layer,
                        outline: rules.outline(item, layer),
                        side: short_side(&pad.on(layer)),
                    }),
            );
        }
    }
    pins
}

/// The shorter side of a pad. One with a shape of its own has none, as its size is that of the small pad it's built on.
pub(crate) fn short_side(pad: &Pad) -> Option<Nm> {
    let has_own = matches!(pad.shape, PadShape::Custom { .. });
    (!has_own).then(|| pad.size.0.min(pad.size.1))
}

/// How wide a pad is at a place in it: its shorter side, or the shortest way across. No more than `most`.
pub(crate) fn across((side, outline): (Option<Nm>, &Outline), at: Point, most: Nm) -> Nm {
    if let Some(side) = side {
        return side.min(most);
    }
    let chord = |(x, y): (Nm, Nm)| {
        let end = |by: Nm| Point::new(at.x + x * by, at.y + y * by);
        (to_edge(outline, at, end(most)) + to_edge(outline, at, end(-most))) as Nm
    };
    let ways = [(1, 0), (0, 1), (1, 1), (1, -1)];
    ways.into_iter().map(chord).fold(most, Nm::min)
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
fn narrow(tracks: &[Track], met: &mut [[End; 2]], (mut n, mut which): (usize, usize), mut neck: Neck) {
    // Each step uses up a track, so it ends.
    for _ in 0..tracks.len() {
        met[n][which].neck = Some(neck);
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
fn cut(track: &Track, met: [End; 2]) -> Vec<Track> {
    let necks = met.map(|end| end.neck);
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
    let [first, last] = met.map(|end| end.neck.map_or(0.0, |neck| neck.long).max(end.inside));
    if whole - first - last < track.width as f64 {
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
    use ecad_model::{Fill, LineStyle, Shape, ShapeKind, mm};

    use super::*;
    use crate::sketch::{self, At};

    /// Tracks of 0.5 mm between pads of 0.25 mm by 1 mm, which stand upright.
    fn necked(tracks: &[(At, At)], pads: &[At]) -> Vec<(Point, Point, Nm)> {
        necked_to(tracks, pads, None)
    }

    /// The same with a round pad of 0.5 mm.
    fn necked_to(tracks: &[(At, At)], pads: &[At], wide: Option<At>) -> Vec<(Point, Point, Nm)> {
        let mut board = sketch::board(2, 1);
        let pad = |&at: &At| Pad {
            shape: ecad_model::PadShape::Rect,
            size: (mm(0.25), mm(1.0)),
            ..sketch::pad(1, at)
        };
        let round = |at: At| Pad {
            size: (mm(0.5), mm(0.5)),
            ..sketch::pad(1, at)
        };
        let all = pads.iter().map(pad).chain(wide.map(round)).collect();
        board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), all))]);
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
    fn a_pad_with_a_shape_of_its_own_is_as_wide_as_its_copper() {
        // It is drawn as the same bar, 0.25 mm by 1 mm, on a pad of a hundredth of a millimetre.
        let bar = Shape {
            kind: ShapeKind::Line {
                start: sketch::at((0.0, -0.375)),
                end: sketch::at((0.0, 0.375)),
            },
            width: mm(0.25),
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        };
        let pad = Pad {
            shape: PadShape::Custom {
                rect: true,
                parts: vec![bar],
            },
            size: (mm(0.01), mm(0.01)),
            ..sketch::pad(1, (0.0, 0.0))
        };
        let mut board = sketch::board(2, 1);
        board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), vec![pad]))]);
        board.tracks = Arc::new(vec![Track {
            width: mm(0.5),
            ..sketch::track(1, 0, (0.0, 0.0), (0.0, 5.0))
        }]);
        let rules = Rules::new(&board, &Default::default(), |_, _, _| Default::default());
        let widths: Vec<Nm> = neck_to_pads(&rules, 0)
            .unwrap()
            .tracks
            .iter()
            .map(|track| track.width)
            .collect();
        assert!((widths[0] - mm(0.25)).abs() <= 20_000, "{widths:?}");
        assert_eq!(widths[1], mm(0.5));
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
        // 0.4 mm between the neck and the other pad, which is as wide as the track, are no more than a blob.
        let link = [((0.0, 0.0), (0.0, 1.4))];
        assert_eq!(necked(&link, &[(0.0, 0.0)]).len(), 2);
        let wide = Some((0.0, 1.4));
        assert_eq!(
            necked_to(&link, &[(0.0, 0.0)], wide),
            [line((0.0, 0.0), (0.0, 1.4), 0.25)]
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
