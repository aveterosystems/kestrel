//! How whole a ground is, on boards whose answer is known on paper.

use ecad_check::ground::{Detour, Ground, lines};
use ecad_model::{Board, to_mm};

type At = (f64, f64);

/// Two layers, 100 x 60 mm, 1.6 mm thick.
const START: &str = r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6))
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
    (net 0 "") (net 1 "SIG") (net 2 "GND") (net 3 "+5V") (net 4 "LOUD")
    (gr_rect (start 0 0) (end 100 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
"#;
const NAMES: [&str; 5] = ["", "SIG", "GND", "+5V", "LOUD"];

/// Up to 0.1 mm at either end is lost to the squares.
const NEAR: f64 = 0.3;

fn board(body: &[String]) -> Board {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("ecad-ground-{}-{count}.kicad_pcb", std::process::id()));
    std::fs::write(&path, format!("{START}{})", body.concat())).unwrap();
    let loaded = ecad_kicad::load_board(&path);
    std::fs::remove_file(&path).unwrap();
    loaded.unwrap().board
}

fn track(net: usize, layer: &str, (a, b): At, (c, d): At) -> String {
    format!("(segment (start {a} {b}) (end {c} {d}) (width 0.2) (layer \"{layer}\") (net {net}))\n")
}

fn via(net: usize, (x, y): At) -> String {
    format!("(via (at {x} {y}) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net {net}))\n")
}

fn rect([(a, b), (c, d)]: [At; 2]) -> String {
    format!("(pts (xy {a} {b}) (xy {c} {b}) (xy {c} {d}) (xy {a} {d}))")
}

/// A ground area with the pieces it is filled with.
fn ground(layer: &str, outline: [At; 2], pieces: &[[At; 2]]) -> String {
    let fill = |piece: &[At; 2]| format!("(filled_polygon (layer \"{layer}\") {})", rect(*piece));
    let fills: String = pieces.iter().map(fill).collect();
    format!(
        "(zone (net 2) (net_name \"GND\") (layer \"{layer}\") (hatch edge 0.5) (connect_pads (clearance 0.2))
        (min_thickness 0.1) (fill yes) (polygon {}) {fills})\n",
        rect(outline)
    )
}

const ALL: [At; 2] = [(0.0, 0.0), (100.0, 60.0)];

/// Ground over the whole lower layer but for an opening.
fn ground_with(opening: [At; 2]) -> String {
    let [(left, top), (right, bottom)] = opening;
    let pieces = [
        [(0.0, 0.0), (left, 60.0)],
        [(right, 0.0), (100.0, 60.0)],
        [(left, 0.0), (right, top)],
        [(left, bottom), (right, 60.0)],
    ];
    ground("B.Cu", ALL, &pieces)
}

/// 20 mm long and 1 mm wide, across the way of a track at y = 30.
const SLOT: [At; 2] = [(40.0, 20.0), (41.0, 40.0)];

/// A part with a pad on a net and one on the ground, both through the board.
fn part(net: usize, (x, y): At) -> String {
    let pad = |number: u8, y: f64, net: usize| {
        format!(
            "(pad \"{number}\" thru_hole circle (at 0 {y}) (size 1 1) (drill 0.5) (layers \"*.Cu\") (net {net} \"{}\"))",
            NAMES[net]
        )
    };
    format!(
        "(footprint \"J\" (layer \"F.Cu\") (at {x} {y}) {} {})\n",
        pad(1, -2.0, net),
        pad(2, 0.0, 2)
    )
}

/// The one place where a current goes round something.
fn only(ground: &Ground) -> &Detour {
    assert_eq!(ground.returns.len(), 1, "{ground:#?}");
    assert_eq!(ground.returns[0].detours.len(), 1, "{ground:#?}");
    &ground.returns[0].detours[0]
}

#[track_caller]
fn assert_near(found: i64, wanted: f64) {
    let found = to_mm(found);
    assert!((found - wanted).abs() <= NEAR, "{found} mm, not {wanted}");
}

#[test]
fn a_whole_ground_has_nothing_to_go_round() {
    let board = board(&[
        ground("B.Cu", ALL, &[ALL]),
        track(1, "F.Cu", (20.0, 30.0), (80.0, 30.0)),
    ]);
    let ground = Ground::of(&board);
    assert!(ground.is_filled && ground.runs.is_empty() && ground.cuts.is_empty() && ground.returns.is_empty());
    assert_eq!((ground.longer, ground.extra()), (0.0, 0));
    assert_eq!(
        lines(&board),
        [
            "Ground layer B.Cu: no tracks of other nets.",
            "No return current has to go round a cut. Ways through the ground: 0.0 % longer than straight on average.",
        ]
    );
}

#[test]
fn a_signal_over_a_slot_goes_round_its_nearer_end() {
    // Over the middle it is 10 mm to the end, 1 mm across and 10 mm back, where straight over is 1 mm. Half the slot
    // lies between the two ways. 5 mm from an end it is half as much.
    for (y, further) in [(30.0, 20.0), (25.0, 10.0)] {
        let track = track(1, "F.Cu", (20.0, y), (80.0, y));
        let ground = Ground::of(&board(&[ground_with(SLOT), track]));
        let detour = only(&ground);
        assert_near(detour.straight, 1.0);
        assert_near(detour.extra.unwrap(), further);
        assert_near(detour.way.as_ref().unwrap().length(), further + 1.0);
        // The way keeps to the squares beside the slot, so the loop is a tenth wider than the slot.
        let area = detour.area().unwrap();
        assert!((area / (further / 2.0) - 1.1).abs() < 0.02, "{area}");
        assert_eq!(detour.cut, Some(0));
        assert_eq!(ground.extra(), detour.extra.unwrap());
        // From corner to corner.
        assert_near(ground.cuts[0].length, 20f64.hypot(1.0));
        assert!(ground.longer > 0.0);
    }
}

#[test]
fn a_track_along_a_slot_has_no_ground_under_it_but_its_ends_are_near() {
    // It enters at the upper end of the slot and leaves at the lower one, so the way beside the slot is as short.
    let track = track(1, "F.Cu", (40.5, 10.0), (40.5, 50.0));
    let ground = Ground::of(&board(&[ground_with(SLOT), track]));
    let further = ground.extra() as f64 / 1e6;
    assert!(further < 1.0, "{further}");
}

#[test]
fn tracks_side_by_side_make_one_cut() {
    let opening = [(30.0, 28.0), (60.0, 30.0)];
    let ground = Ground::of(&board(&[
        ground_with(opening),
        track(1, "B.Cu", (30.5, 28.5), (59.5, 28.5)),
        track(4, "B.Cu", (30.5, 29.5), (50.5, 29.5)),
        track(4, "B.Cu", (50.5, 29.5), (59.0, 29.5)),
    ]));
    // The two tracks of LOUD are one run.
    let runs: Vec<(u32, f64)> = ground.runs.iter().map(|run| (run.net.0, to_mm(run.length))).collect();
    assert_eq!(runs, [(1, 29.0), (4, 28.5)]);
    assert_eq!(ground.cuts.len(), 1);
    assert_near(ground.cuts[0].length, 30f64.hypot(2.0));
    assert_eq!(ground.cuts[0].nets.iter().map(|net| net.0).collect::<Vec<_>>(), [1, 4]);
}

#[test]
fn ground_above_a_slot_bridges_it_through_vias() {
    let above = [(37.0, 26.0), (44.0, 29.0)];
    let signal = track(1, "F.Cu", (20.0, 30.0), (80.0, 30.0));
    let bridge = ground("F.Cu", above, &[above]);
    let (left, right) = (via(2, (38.0, 28.0)), via(2, (43.0, 28.0)));
    let found = Ground::of(&board(&[
        ground_with(SLOT),
        signal.clone(),
        bridge.clone(),
        left.clone(),
        right,
    ]));
    let way = only(&found).way.as_ref().unwrap();
    assert_eq!(way.through, 3_200_000);
    assert_near(way.along, 2.0 * 2f64.hypot(2.0) + 5.0);

    // With a via on one side only it is no bridge.
    let found = Ground::of(&board(&[ground_with(SLOT), signal, bridge, left]));
    let way = only(&found).way.as_ref().unwrap();
    assert_eq!(way.through, 0);
    assert_near(way.along, 21.0);
}

#[test]
fn a_slot_in_from_the_edge_is_gone_round_at_its_inner_end() {
    let open = [(40.0, 0.0), (41.0, 30.0)];
    let track = track(1, "F.Cu", (20.0, 15.0), (80.0, 15.0));
    let ground = Ground::of(&board(&[ground_with(open), track]));
    assert_near(only(&ground).extra.unwrap(), 30.0);
}

#[test]
fn ground_in_two_halves_is_no_way_back() {
    let halves = [[(0.0, 0.0), (40.0, 60.0)], [(41.0, 0.0), (100.0, 60.0)]];
    let board = board(&[
        ground("B.Cu", ALL, &halves),
        track(1, "F.Cu", (20.0, 30.0), (80.0, 30.0)),
    ]);
    let ground = Ground::of(&board);
    assert!(ground.returns[0].is_cut_off());
    assert_eq!(only(&ground).way, None);
    assert!(
        lines(&board)[1].contains("Worst way back: SIG has none at 40.5,30.0"),
        "{:?}",
        lines(&board)
    );
}

#[test]
fn a_supply_is_followed_from_part_to_part() {
    let ground = Ground::of(&board(&[
        ground_with(SLOT),
        part(3, (20.0, 30.0)),
        part(3, (60.0, 30.0)),
    ]));
    let further = 20f64.hypot(10.0) + 1.0 + 19f64.hypot(10.0) - 40.0;
    assert!(ground.returns[0].is_supply);
    assert_near(only(&ground).extra.unwrap(), further);
}

#[test]
fn the_ring_round_a_nets_own_via_is_no_cut_on_its_way() {
    let ring = [(39.5, 29.5), (40.5, 30.5)];
    let ground = Ground::of(&board(&[
        ground_with(ring),
        track(1, "F.Cu", (20.0, 30.0), (80.0, 30.0)),
        via(1, (40.0, 30.0)),
    ]));
    assert!(ground.returns.is_empty(), "{:?}", ground.returns);
}

#[test]
fn it_says_what_is_missing() {
    let signal = track(1, "B.Cu", (20.0, 30.0), (30.0, 30.0));
    let none = board(std::slice::from_ref(&signal));
    assert_eq!(Ground::of(&none), Ground::default());
    assert_eq!(
        lines(&none),
        ["No ground layer: no layer has a ground area over half of the board."]
    );

    let not_filled = board(&[signal, ground("B.Cu", ALL, &[])]);
    let ground = Ground::of(&not_filled);
    assert!(!ground.is_filled && ground.cuts.is_empty());
    assert_eq!(
        lines(&not_filled),
        [
            "Ground layer B.Cu: 1 run of other nets, 10 mm, longest SIG 10 mm from 30.0,30.0 to 20.0,30.0.",
            "It isn't filled, so its cuts and the ways back aren't known.",
        ]
    );
}

#[test]
fn it_says_the_longest_cut_and_the_worst_way_back() {
    let board = board(&[
        ground_with(SLOT),
        track(4, "B.Cu", (40.5, 21.0), (40.5, 39.0)),
        track(1, "F.Cu", (20.0, 30.0), (80.0, 30.0)),
    ]);
    let second = &lines(&board)[1];
    let start = "Longest cut 20 mm at 40.5,30.0 by LOUD. Worst way back: SIG goes 20 mm further round the cut at ";
    assert!(second.starts_with(start), "{second}");
}

#[test]
fn a_wide_clearance_is_named_where_currents_go_round() {
    let track = || track(1, "F.Cu", (20.0, 30.0), (80.0, 30.0));
    let with = |clearance: &str, area: String| {
        let area = area.replace("(clearance 0.2)", &format!("(clearance {clearance})"));
        lines(&board(&[area, track()])).pop().unwrap()
    };
    let hint = "The ground area keeps 0.5 mm from other nets, which cuts it between vias close together. Try 0.2 mm.";
    assert_eq!(with("0.5", ground_with(SLOT)), hint);
    assert_ne!(with("0.25", ground_with(SLOT)), hint);
    assert_ne!(with("0.5", ground("B.Cu", ALL, &[ALL])), hint);
}
