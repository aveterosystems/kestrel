//! Routing both halves of a differential pair together: at the width and gap of their class, through corners and
//! round what is in the way, and through two vias.

mod common;

use std::sync::Arc;

use common::sketch::{At, at, pad, part, track};
use common::*;
use ecad_connect::Connectivity;
use ecad_edit::Command;
use ecad_model::*;
use ecad_route::*;
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

/// Pads of 0.25 mm of the pair "D_P" and "D_N" at both ends, 0.6 mm apart, with a pair width of 0.2 mm and a gap
/// of 0.2 mm, and `more` pads of other nets.
fn board_with(more: Vec<Pad>) -> Board {
    let small = |net, place: At| Pad {
        size: (mm(0.25), mm(0.25)),
        ..pad(net, place)
    };
    let mut pads = vec![
        small(1, (0.0, 0.3)),
        small(2, (0.0, -0.3)),
        small(1, (20.0, 0.3)),
        small(2, (20.0, -0.3)),
    ];
    pads.extend(more);
    let mut board = board();
    let nets = Arc::make_mut(&mut board.nets);
    (nets[1].name, nets[2].name) = ("D_P".into(), "D_N".into());
    let class = &mut Arc::make_mut(&mut board.classes)[0];
    (class.pair_width, class.pair_gap) = (Some(mm(0.2)), Some(mm(0.2)));
    board.footprints = Arc::new(vec![Arc::new(part((0.0, 0.0), pads))]);
    board
}

fn options(mode: Mode) -> Options {
    Options {
        mode,
        reach: mm(0.2),
        ..Options::on(TOP)
    }
}

fn laid(board: &Board, route: &PairRoute) -> Board {
    let command = route.command().expect("something laid");
    assert!(matches!(command, Command::Route { .. }));
    command.on(board).unwrap().board
}

/// The nearest that tracks of two nets come, edge to edge.
fn nearest_edges(board: &Board, a: u32, b: u32) -> f64 {
    let of = |net| board.tracks.iter().filter(move |t| t.net == NetId(net));
    let mut nearest = f64::INFINITY;
    for one in of(a) {
        for other in of(b) {
            let (p, q) = (ends(one), ends(other));
            let middle = segment_gap(p, q);
            nearest = nearest.min(middle - (one.width + other.width) as f64 / 2.0);
        }
    }
    nearest
}

fn segment_gap(a: (Point, Point), b: (Point, Point)) -> f64 {
    let to_segment = |p: Point, (s, e): (Point, Point)| {
        let (dx, dy) = ((e.x - s.x) as f64, (e.y - s.y) as f64);
        let t = (((p.x - s.x) as f64 * dx + (p.y - s.y) as f64 * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
        (s.x as f64 + t * dx - p.x as f64).hypot(s.y as f64 + t * dy - p.y as f64)
    };
    [
        to_segment(a.0, b),
        to_segment(a.1, b),
        to_segment(b.0, a),
        to_segment(b.1, a),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

fn is_joined(board: &Board, net: u32) -> bool {
    Connectivity::new(board).missing_on(NetId(net)) == 0
}

#[test]
fn both_halves_go_together_from_their_pads_to_theirs() {
    let board = board_with(vec![]);
    let mut route = PairRoute::start(world(&board), at((0.0, 0.3)), options(Mode::WalkAround)).unwrap();
    assert_eq!(route.nets(), [NetId(1), NetId(2)]);
    assert_eq!(route.sizes(), (mm(0.2), mm(0.2)));
    route.move_to(at((20.0, 0.3)));
    assert_eq!(route.fix(), Fixed::Arrived);
    let after = laid(&board, &route);
    assert!(is_joined(&after, 1) && is_joined(&after, 2));
    assert!(after.tracks.iter().all(|t| t.width == mm(0.2)));
    // Side by side the gap apart, and no nearer where they lead in from their pads.
    assert!(
        (nearest_edges(&after, 1, 2) - 0.2e6).abs() < 3.0,
        "{}",
        nearest_edges(&after, 1, 2)
    );
}

#[test]
fn the_gap_is_kept_through_corners_and_round_what_is_in_the_way() {
    let block = Pad {
        size: (mm(2.0), mm(2.0)),
        ..pad(3, (10.0, 0.0))
    };
    let board = board_with(vec![block]);
    let mut route = PairRoute::start(world(&board), at((0.0, -0.3)), options(Mode::WalkAround)).unwrap();
    assert_eq!(route.nets(), [NetId(2), NetId(1)]);
    route.move_to(at((20.0, -0.3)));
    assert_eq!(route.fix(), Fixed::Arrived);
    let after = laid(&board, &route);
    assert!(is_joined(&after, 1) && is_joined(&after, 2));
    assert!(
        (nearest_edges(&after, 1, 2) - 0.2e6).abs() < 3.0,
        "{}",
        nearest_edges(&after, 1, 2)
    );
    // Both keep 0.2 mm from the pad in the way.
    let pad = at((10.0, 0.0));
    for t in after.tracks.iter() {
        let gap = segment_gap(ends(t), (pad, pad)) - 1e6 - 0.1e6;
        assert!(gap >= 0.2e6 - 2.0, "{gap}");
    }
    assert!(after.tracks.len() > 6, "it turns");
}

#[test]
fn a_change_of_layer_puts_two_vias_side_by_side() {
    let board = board_with(vec![]);
    let mut route = PairRoute::start(world(&board), at((0.0, 0.3)), options(Mode::WalkAround)).unwrap();
    route.move_to(at((8.0, 0.0)));
    route.change_layer(BOTTOM, Through::All);
    let preview = route.move_to(at((8.0, 0.0)));
    assert_eq!(preview.head.vias.len(), 2);
    assert_eq!(route.fix(), Fixed::GoesOn);
    assert_eq!(route.layer(), BOTTOM);
    route.move_to(at((14.0, 0.0)));
    assert_eq!(route.fix(), Fixed::GoesOn);
    let after = laid(&board, &route);
    assert_eq!(after.vias.len(), 2);
    let [a, b] = [&after.vias[0], &after.vias[1]];
    assert_ne!(a.net, b.net);
    // As far apart as a via and the clearance: 0.6 mm and 0.2 mm.
    assert!((a.at.distance(b.at) - 0.8e6).abs() < 3.0, "{}", a.at.distance(b.at));
    assert!(after.tracks.iter().any(|t| t.layer == BOTTOM && t.net == NetId(1)));
    assert!(after.tracks.iter().any(|t| t.layer == BOTTOM && t.net == NetId(2)));
}

#[test]
fn neither_half_comes_nearer_the_other_half_s_via_than_the_clearance() {
    // Vias dropped wherever the pointer stops, near the pads and round a turn, where the halves run close to them.
    let board = board_with(vec![]);
    let mut checked = 0;
    for x in [0.6, 0.8, 1.0, 1.5, 2.0, 3.0] {
        for y in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            let mut route = PairRoute::start(world(&board), at((0.0, 0.3)), options(Mode::WalkAround)).unwrap();
            route.move_to(at((x, y)));
            route.change_layer(BOTTOM, Through::All);
            if route.fix() != Fixed::GoesOn {
                continue;
            }
            route.move_to(at((x + 4.0, y)));
            route.fix();
            let after = laid(&board, &route);
            for via in after.vias.iter() {
                for track in after.tracks.iter().filter(|t| t.net != via.net) {
                    let gap = segment_gap(ends(track), (via.at, via.at)) - 0.3e6 - 0.1e6;
                    assert!(gap >= 0.2e6 - 3.0, "pointer at ({x}, {y}): {gap} from {via:?}");
                }
            }
            checked += 1;
        }
    }
    assert!(checked > 10, "{checked}");
}

#[test]
fn what_is_in_the_way_is_pushed_aside() {
    let mut board = board_with(vec![]);
    board.tracks = Arc::new(vec![
        track(3, 0, (5.0, 4.0), (8.5, 0.5)),
        track(3, 0, (8.5, 0.5), (11.5, 0.5)),
        track(3, 0, (11.5, 0.5), (15.0, 4.0)),
    ]);
    let mut route = PairRoute::start(world(&board), at((0.0, 0.3)), options(Mode::Push)).unwrap();
    let preview = route.move_to(at((20.0, 0.3)));
    assert!(!preview.pushed.tracks.is_empty(), "the track of net 3 moves");
    assert_eq!(route.fix(), Fixed::Arrived);
    let after = laid(&board, &route);
    assert!(is_joined(&after, 1) && is_joined(&after, 2));
    // The track of net 3 now keeps 0.2 mm from the half beside it.
    assert!(
        nearest_edges(&after, 1, 3) >= 0.2e6 - 2.0,
        "{}",
        nearest_edges(&after, 1, 3)
    );
    assert!(nearest_edges(&after, 2, 3) >= 0.2e6 - 2.0);
}

#[test]
fn a_net_without_a_partner_is_refused() {
    let board = board_with(vec![pad(3, (5.0, 5.0))]);
    let start = |place| PairRoute::start(world(&board), at(place), options(Mode::WalkAround)).err();
    assert_eq!(start((5.0, 5.0)), Some(NoPair::NoPartner));
    assert_eq!(start((9.0, 9.0)), Some(NoPair::NothingThere));
}

#[test]
fn halves_stay_apart_as_their_pads_are_where_they_cannot_come_together() {
    // The far pads are 1.2 mm apart with a small pad of another net between them and two beside them, so the
    // halves must come in apart, as their pads are, and come together at the gap only before the pads.
    let small = |net, place: At| Pad {
        size: (mm(0.25), mm(0.25)),
        ..pad(net, place)
    };
    let between = Pad {
        size: (mm(0.2), mm(0.2)),
        ..pad(3, (19.0, 0.0))
    };
    let beside = |y| Pad {
        shape: PadShape::Rect,
        size: (mm(1.0), mm(0.6)),
        ..pad(3, (19.0, y))
    };
    let mut board = board_with(vec![]);
    let pads = vec![
        small(1, (0.0, 0.3)),
        small(2, (0.0, -0.3)),
        small(1, (20.0, 0.6)),
        small(2, (20.0, -0.6)),
        between,
        beside(1.25),
        beside(-1.25),
    ];
    board.footprints = Arc::new(vec![Arc::new(part((0.0, 0.0), pads))]);
    let mut route = PairRoute::start(world(&board), at((0.0, 0.3)), options(Mode::WalkAround)).unwrap();
    route.move_to(at((20.0, 0.6)));
    assert_eq!(route.fix(), Fixed::Arrived);
    let after = laid(&board, &route);
    assert!(is_joined(&after, 1) && is_joined(&after, 2));
    assert!(nearest_edges(&after, 1, 2) >= 0.2e6 - 3.0);
    let pad = at((19.0, 0.0));
    for t in after.tracks.iter() {
        let gap = segment_gap(ends(t), (pad, pad)) - 0.1e6 - 0.1e6;
        assert!(gap >= 0.2e6 - 2.0, "{gap}");
    }
}

#[test]
fn the_gap_is_never_less_than_the_clearance_between_the_halves() {
    // A rule asks for a gap of 0.1 mm, but the clearance of 0.2 mm between the two nets still holds, as in KiCad.
    let board = board_with(vec![]);
    let rule = "(version 1)\n(rule pairs (constraint diff_pair_gap (opt 0.1mm)) (condition \"A.inDiffPair('*')\"))";
    let settings = DesignSettings {
        custom_rules: Some(rule.into()),
        ..DesignSettings::default()
    };
    let none = |_: &Board, _: &Text, _: Option<&Footprint>| Strokes::default();
    let world = Arc::new(World::new(Arc::new(Rules::new(&board, &settings, none))));
    let route = PairRoute::start(world, at((0.0, 0.3)), options(Mode::WalkAround)).unwrap();
    assert_eq!(route.sizes(), (mm(0.2), mm(0.2)));
}

#[test]
fn a_chosen_width_and_gap_hold_from_the_next_layer_on() {
    let board = board_with(vec![]);
    let own = Options {
        width: Some(mm(0.3)),
        gap: Some(mm(0.25)),
        via: Some((mm(0.8), mm(0.4))),
        ..options(Mode::WalkAround)
    };
    let mut route = PairRoute::start(world(&board), at((0.0, 0.3)), own).unwrap();
    assert_eq!(route.sizes(), (mm(0.3), mm(0.25)));
    // Before the first click another size counts at once, and never less than the clearance of 0.2 mm.
    route.set_sizes(Some(mm(0.25)), Some(mm(0.1)));
    assert_eq!(route.sizes(), (mm(0.25), mm(0.2)));
    route.move_to(at((5.0, 0.0)));
    assert_eq!(route.fix(), Fixed::GoesOn);
    // What a click has fixed keeps its size, and the next layer takes the new one.
    route.set_sizes(Some(mm(0.4)), None);
    assert_eq!(route.sizes(), (mm(0.25), mm(0.2)));
    route.change_layer(BOTTOM, Through::All);
    route.move_to(at((8.0, 0.0)));
    assert_eq!(route.fix(), Fixed::GoesOn);
    assert_eq!(route.sizes(), (mm(0.4), mm(0.2)));
    route.move_to(at((14.0, 0.0)));
    assert_eq!(route.fix(), Fixed::GoesOn);
    let after = laid(&board, &route);
    for track in after.tracks.iter() {
        let wide = if track.layer == TOP { 0.25 } else { 0.4 };
        assert_eq!(track.width, mm(wide));
    }
    assert!(after.vias.iter().all(|via| (via.size, via.drill) == (mm(0.8), mm(0.4))));
    // Going back to the first layer gives its own size back.
    route.take_back();
    route.take_back();
    assert_eq!((route.layer(), route.sizes()), (TOP, (mm(0.25), mm(0.2))));
}
