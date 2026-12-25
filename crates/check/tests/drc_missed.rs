//! Problems that the checks once passed over without a word, each on a board of a few items.

mod sketch;

use ecad_check::drc::{Kind, empty_areas, rules_in_time};
use ecad_model::mm;
use ecad_rules::Rules;
use sketch::*;

fn part(name: &str, inside: &str) -> String {
    format!("(footprint \"{name}\" (layer \"F.Cu\") (at 0 0) {inside})\n")
}

fn found(name: &str, body: &str, rules: &str) -> Vec<Kind> {
    kinds(&check(name, body, rules))
}

const NO_CLEARANCE: &str = "(rule none (constraint clearance (min 0mm)))";
const MAY_OVERLAP: &str = "(rule overlap (constraint clearance (min -1mm)))";

fn square(net: u32, from: (f64, f64), to: (f64, f64)) -> String {
    zone(net, &[from, (to.0, from.1), to, (from.0, to.1)])
}

#[test]
fn copper_may_not_touch_where_no_clearance_is_asked_for() {
    let line = track(1, (0.0, 0.0), (10.0, 0.0));
    let crossing = line.clone() + &track(2, (5.0, -5.0), (5.0, 5.0));
    assert_eq!(found("cross", &crossing, NO_CLEARANCE), [Kind::TracksCrossing]);
    assert_eq!(found("allowed", &crossing, MAY_OVERLAP), []);
    let onto_via = line.clone() + &via(2, (10.0, 0.3), 0.8, 0.3);
    assert_eq!(
        found("via", &onto_via, NO_CLEARANCE),
        [Kind::Short, Kind::HoleClearance]
    );
    // A nanometre apart is enough then, and none is not.
    let beside = |y: f64| line.clone() + &track(2, (0.0, y), (10.0, y));
    assert_eq!(found("beside", &beside(0.200001), NO_CLEARANCE), []);
    assert_eq!(found("touching", &beside(0.2), NO_CLEARANCE), [Kind::Short]);

    let is_short = |body: String| {
        let found = found("fill", &body, NO_CLEARANCE);
        found.contains(&Kind::Short)
    };
    assert!(is_short(line + &square(2, (4.0, -2.0), (6.0, 2.0))));
    assert!(is_short(
        square(1, (0.0, 0.0), (5.0, 5.0)) + &square(2, (4.0, 0.0), (9.0, 5.0))
    ));
}

#[test]
fn a_track_in_the_fill_of_another_net_is_a_short() {
    let body = square(1, (0.0, 0.0), (9.0, 9.0)) + &track(2, (2.0, 2.0), (7.0, 7.0));
    let found = check("in-fill", &body, "");
    let short = found.iter().find(|f| f.kind == Kind::Short).unwrap();
    assert_eq!(short.note.as_deref(), Some("B and A"));
}

#[test]
fn what_is_wrong_on_one_layer_does_not_hide_the_rest_on_another() {
    // Too close to the via's hole on top, where it has no ring, and on its ring below.
    let bare_on_top = "(via (at 5 0) (size 0.8) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net 2))\n";
    let pad = |layer: &str, y: f64| {
        format!("(pad \"1\" smd rect (at 5 {y}) (size 4 0.2) (layers \"{layer}\") (net 1 \"A\"))")
    };
    let near = part("P", &(pad("F.Cu", 0.65) + &pad("B.Cu", 0.3).replace("\"1\"", "\"2\"")));
    let found = found("layers", &(bare_on_top.to_owned() + &near), "");
    assert!(
        found.contains(&Kind::Clearance) && found.contains(&Kind::Short),
        "{found:?}"
    );
    // One pad of all layers against two fills of one zone.
    let fills =
        "(zone (net 1) (net_name \"A\") (layers \"F.Cu\" \"B.Cu\") (hatch edge 0.5) (connect_pads yes (clearance 0.2))
        (min_thickness 0.1) (fill yes) (polygon (pts (xy 0 0) (xy 9 0) (xy 9 9) (xy 0 9)))
        (filled_polygon (layer \"F.Cu\") (pts (xy 0 0.5) (xy 9 0.5) (xy 9 9) (xy 0 9)))
        (filled_polygon (layer \"B.Cu\") (pts (xy 0 0) (xy 9 0) (xy 9 9) (xy 0 9))))\n";
    let body = fills.to_owned() + &via(2, (4.0, 0.0), 0.8, 0.3);
    let found = self::found("fills", &body, "");
    assert!(
        found.contains(&Kind::Clearance) && found.contains(&Kind::Short),
        "{found:?}"
    );
}

#[test]
fn zones_in_footprints_keep_their_own_distance() {
    let own = square(1, (0.0, 0.0), (5.0, 5.0)).replace("(clearance 0.2)", "(clearance 1)");
    let body = part("Z", &own) + &track(2, (6.0, 0.0), (6.0, 5.0));
    assert!(found("in-part", &body, "").contains(&Kind::Clearance));
}

#[test]
fn a_track_may_not_run_past_its_pad_of_a_net_tie() {
    let pad = |number: u32, x: f64, net: &str| {
        format!("(pad \"{number}\" smd rect (at {x} 0) (size 1 1) (layers \"F.Cu\") (net {net}))\n")
    };
    let bridge = "(fp_line (start 0 0) (end 2 0) (stroke (width 0.3) (type solid)) (layer \"F.Cu\"))";
    let tie = "(net_tie_pad_groups \"1, 2\")".to_owned() + &pad(1, 0.0, "1 \"A\"") + &pad(2, 2.0, "2 \"B\"") + bridge;
    let tie = part("NT", &tie);
    assert_eq!(
        found("tie", &(tie.clone() + &track(1, (-5.0, 0.0), (0.0, 0.0))), ""),
        []
    );
    let past = tie + &track(1, (-5.0, 0.0), (2.0, 0.0));
    assert_eq!(found("past", &past, ""), [Kind::Short]);
}

#[test]
fn holes_may_not_overlap_whatever_is_asked_for() {
    let holes = via(1, (0.0, 0.0), 0.6, 0.3) + &via(1, (0.2, 0.0), 0.6, 0.3);
    let none = "(rule none (constraint hole_to_hole (min 0mm)))";
    assert_eq!(found("holes", &holes, none), [Kind::HoleToHole]);
}

#[test]
fn a_rule_for_the_ring_counts_on_its_own_layer() {
    let rule = "(rule below (layer \"B.Cu\") (constraint annular_width (min 0.2mm)))";
    let ring = via(1, (0.0, 0.0), 0.6, 0.3);
    assert_eq!(found("ring-rule", &ring, rule), [Kind::AnnularWidth]);
    assert_eq!(found("ring", &ring, ""), []);
}

#[test]
fn a_slot_in_a_pad_that_is_narrower_than_a_degree_shows_in_its_ring() {
    // A pad 4 mm wide, with a cut 10 µm wide that nearly reaches its hole at 0.3 degrees off a whole one.
    let (sin, cos) = 30.3f64.to_radians().sin_cos();
    let at = |r: f64, side: f64| format!("(xy {:.6} {:.6})", r * cos - side * sin, r * sin + side * cos);
    let outer = 1.99f64;
    let around = (1..720).map(|n| 30.3 + f64::from(n) / 2.0).map(|angle| {
        let (sin, cos) = angle.to_radians().sin_cos();
        format!("(xy {:.6} {:.6})", outer * cos, outer * sin)
    });
    let ring: String = [at(0.55, 0.005), at(outer, 0.005)]
        .into_iter()
        .chain(around)
        .chain([at(outer, -0.005), at(0.55, -0.005)])
        .collect();
    let pad = format!(
        "(pad \"1\" thru_hole custom (at 0 0) (size 1 1) (drill 1) (layers \"*.Cu\") (net 1 \"A\")
        (options (clearance outline) (anchor circle))
        (primitives (gr_poly (pts {ring}) (width 0) (fill yes))))"
    );
    let found = check("cut", &part("C", &pad), "");
    let ring = found.iter().find(|f| f.kind == Kind::AnnularWidth).unwrap();
    assert!((ring.found.unwrap() - mm(0.05)).abs() < 100, "{ring:?}");
}

#[test]
fn tracks_and_vias_that_are_not_on_the_board_are_told() {
    let edge =
        drawn("Edge.Cuts", "gr_rect (start 0 0) (end 20 20)") + &drawn("Edge.Cuts", "gr_rect (start 5 5) (end 15 15)");
    let on = track(1, (2.0, 2.0), (18.0, 2.0));
    assert_eq!(found("on", &(edge.clone() + &on), ""), []);
    let outside = edge.clone() + &track(1, (30.0, 2.0), (40.0, 2.0));
    assert_eq!(found("outside", &outside, ""), [Kind::EdgeClearance]);
    let in_a_hole = edge + &via(1, (10.0, 10.0), 0.8, 0.3);
    assert_eq!(found("in-a-hole", &in_a_hole, ""), [Kind::EdgeClearance]);
}

#[test]
fn a_track_without_a_net_may_not_cross_a_bare_hole() {
    let hole = part(
        "H",
        "(pad \"\" np_thru_hole circle (at 5 0) (size 2 2) (drill 2) (layers \"*.Cu\" \"*.Mask\"))",
    );
    let body = hole + &track(0, (0.0, 0.0), (10.0, 0.0));
    assert_eq!(found("bare", &body, ""), [Kind::HoleClearance]);
}

#[test]
fn a_pad_without_a_size_cannot_be_made() {
    for size in ["0 0", "1 -1", "-1 1"] {
        let pad = pad(1).replace("size 1 1", &format!("size {size}"));
        assert_eq!(
            found("no-size", &part("S", &pad), ""),
            [Kind::PadStackInvalid],
            "{size}"
        );
    }
}

#[test]
fn rules_in_time_and_areas_without_copper_are_named() {
    let rules = "(rule slow (constraint length (max 100ps))) (rule long (constraint length (max 100mm)))
        (rule apart (constraint skew (max 5ps)))";
    let empty = square(1, (0.0, 0.0), (5.0, 5.0));
    let empty = empty.split("(filled_polygon").next().unwrap().to_owned() + ")\n";
    let half = square(1, (6.0, 10.0), (9.0, 15.0)).replacen("(layer \"F.Cu\")", "(layers \"F.Cu\" \"B.Cu\")", 1);
    let body = square(1, (6.0, 0.0), (9.0, 5.0)) + &empty + &half;
    let (board, settings) = Files::new("time", &body, rules, "", "[]").load();
    assert_eq!(empty_areas(&board), 2);
    let named = |settings| rules_in_time(&Rules::new(&board, settings, no_text)).join(" ");
    assert_eq!(named(&settings), "slow apart");
    let (board, settings) = Files::new("time", &body, rules, "\"skew_out_of_range\": \"ignore\"", "[]").load();
    assert_eq!(rules_in_time(&Rules::new(&board, &settings, no_text)), ["slow"]);
}

#[test]
fn a_way_between_two_parts_has_all_that_lies_on_it() {
    // Both ways go through the via at U2, whose pad is on the other side of the board.
    let part = |name: &str, x: f64, side: &str| {
        let pad = pad(1).replace("\"F.Cu\" \"F.Mask\"", side);
        format!(
            "(footprint \"{name}\" (layer \"F.Cu\") (at {x} 0) (property \"Reference\" \"{name}\" (at 0 0)
            (layer \"F.SilkS\")) {pad})\n"
        )
    };
    let parts = part("U1", 0.0, "\"F.Cu\"") + &part("U2", 10.0, "\"B.Cu\"") + &part("U3", 15.0, "\"F.Cu\"");
    let tracks = track(1, (0.0, 0.0), (10.0, 0.0)) + &track(1, (10.0, 0.0), (15.0, 0.0));
    let body = parts + &tracks + &via(1, (10.0, 0.0), 0.8, 0.3);
    let rules = |first: f64| {
        format!(
            "(rule first (constraint length (max {first}mm)) (condition \"A.fromTo('U1-*', 'U2-*')\"))
            (rule second (constraint length (max 7mm)) (condition \"A.fromTo('U2-*', 'U3-*')\"))"
        )
    };
    assert_eq!(found("ways", &body, &rules(11.0)), [Kind::Length]);
    assert_eq!(found("ways", &body, &rules(12.0)), []);
}

fn arc(net: u32, [start, mid, end]: [(f64, f64); 3]) -> String {
    let [(a, b), (c, d), (e, f)] = [start, mid, end];
    format!(
        "(arc (start {a} {b}) (mid {c} {d}) (end {e} {f}) (width 0.2) (layer \"F.Cu\") (net {net})
        (uuid \"0b-{net}-{a}-{b}\"))\n"
    )
}

#[test]
fn an_arc_whose_middle_lies_past_its_end_is_the_short_one() {
    // A circle 30 mm in radius round (0.5, 30), as KiCad's own Gerber files draw it.
    let nearly_straight = arc(1, [(0.0, 0.0), (1.5, 0.0125), (1.0, 0.0)]);
    let far_side = nearly_straight.clone() + &track(2, (-5.0, 60.0), (5.0, 60.0));
    assert_eq!(found("long-way", &far_side, ""), []);
    let beside = nearly_straight + &track(2, (0.2, -0.3), (0.8, -0.3));
    assert_eq!(found("beside", &beside, ""), [Kind::Clearance]);
}

#[test]
fn arcs_that_run_into_each_other_are_told() {
    let bend = arc(1, [(0.0, 0.0), (3.0, 1.0), (6.0, 0.0)]);
    let over = arc(2, [(0.0, 1.05), (3.0, 1.15), (6.0, 1.05)]);
    let shorts = found("arcs", &(bend + &over), "");
    assert!(
        shorts.contains(&Kind::Short) || shorts.contains(&Kind::TracksCrossing),
        "{shorts:?}"
    );
}

#[test]
fn a_fill_over_a_bare_hole_is_told_even_without_a_clearance() {
    let hole = |x: f64| {
        let hole = "(pad \"\" np_thru_hole circle (at AT) (size 2 2) (drill 2) (layers \"*.Cu\" \"*.Mask\"))";
        part("H", &hole.replace("AT", &format!("{x} 5")))
    };
    let none = "(rule none (constraint hole_clearance (min 0mm)))";
    let fill = square(1, (0.0, 0.0), (10.0, 10.0));
    let over = found("over", &(hole(5.0) + &fill), none);
    assert!(over.contains(&Kind::HoleClearance), "{over:?}");
    assert!(!found("away", &(hole(12.0) + &fill), none).contains(&Kind::HoleClearance));
}

#[test]
fn a_hole_wider_than_its_copper_keeps_its_distance() {
    // The hole ends 0.1 mm from the track, and the copper of the pad 0.45 mm.
    let pad = "(pad \"1\" thru_hole circle (at 0 0) (size 0.1 0.1) (drill 0.8) (layers \"*.Cu\") (net 1 \"A\"))";
    let body = part("H", pad) + &track(2, (-5.0, 0.6), (5.0, 0.6));
    let found = found("overhang", &body, "");
    assert!(found.contains(&Kind::HoleClearance), "{found:?}");
}
