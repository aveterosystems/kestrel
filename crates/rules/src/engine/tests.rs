use std::sync::Arc;

use ecad_model::*;

use super::*;
use crate::sample::*;

fn rules(custom: &str, change: impl FnOnce(&mut Board)) -> Rules {
    let mut board = board();
    change(&mut board);
    let settings = DesignSettings {
        custom_rules: Some(format!("(version 1)\n{custom}").into()),
        ..Default::default()
    };
    let rules = Rules::new(&board, &settings, no_text);
    assert_eq!(rules.problems(), &[]);
    rules
}

fn clearance(rules: &Rules, a: Item, b: Item) -> (f64, String) {
    let answer = rules.ask(Constraint::Clearance, a, Some(b), Some(TOP));
    (to_mm(answer.least()), rules.explain(answer.reason))
}

fn wire(net: NetId) -> Track {
    track(net, TOP, (0.0, 0.0), (1.0, 0.0))
}

#[test]
fn the_larger_class_wins_except_inside_a_pair() {
    let rules = rules("", |_| {});
    let between = |a, b| clearance(&rules, Item::Track(&wire(a)), Item::Track(&wire(b)));
    assert_eq!(between(GND, HV), (2.0, "net class 'HV'".to_owned()));
    assert_eq!(between(HV, USB_P), (2.0, "net class 'HV'".to_owned()));
    assert_eq!(between(GND, USB_P), (0.3, "net class 'Fast'".to_owned()));
    assert_eq!(
        between(USB_N, USB_P),
        (0.15, "net class 'Fast' (differential pair)".to_owned())
    );
}

#[test]
fn the_last_custom_rule_that_fits_wins() {
    let rules = rules(
        r#"(rule all (constraint clearance (min 0.5mm)))
        (rule inner (layer inner) (constraint clearance (min 0.7mm)))
        (rule hv (severity warning) (condition "A.NetClass == 'HV'") (constraint clearance (min 3mm)))"#,
        |_| {},
    );
    let ask = |a, b, layer| {
        let (a, b) = (wire(a), wire(b));
        rules.ask(
            Constraint::Clearance,
            Item::Track(&a),
            Some(Item::Track(&b)),
            Some(layer),
        )
    };
    let found = |answer: Answer| (to_mm(answer.least()), rules.explain(answer.reason), answer.severity);
    assert_eq!(found(ask(GND, USB_P, TOP)), (0.5, "rule 'all'".to_owned(), None));
    assert_eq!(found(ask(GND, USB_P, MIDDLE)), (0.7, "rule 'inner'".to_owned(), None));
    assert_eq!(
        found(ask(GND, HV, MIDDLE)),
        (3.0, "rule 'hv'".to_owned(), Some(Severity::Warning))
    );
    assert_eq!(rules.largest(Constraint::Clearance), mm(3.0));
}

#[test]
fn limits_that_a_custom_rule_leaves_out_stay() {
    let rules = rules("(rule wide (constraint track_width (max 1mm)))", |_| {});
    let track = wire(USB_P);
    let answer = rules.ask(Constraint::TrackWidth, Item::Track(&track), None, Some(TOP));
    assert_eq!((answer.min, answer.max), (Some(mm(0.2)), Some(mm(1.0))));
    assert_eq!(rules.explain(answer.reason), "rule 'wide'");
}

#[test]
fn pads_and_zones_ask_for_their_own() {
    let mut f = footprint(
        "U1",
        (0.0, 0.0),
        vec![pad("1", GND, (0.0, 0.0)), pad("2", GND, (2.0, 0.0))],
    );
    f.clearance = Some(mm(0.01));
    f.pads[0].clearance = Some(mm(0.8));
    let f = Arc::new(f);
    let rules = rules("(rule all (constraint clearance (min 5mm)))", |board| {
        board.footprints = Arc::new(vec![f.clone()]);
    });
    let (hv, fill) = (wire(HV), zone("", USB_P, (0.0, 0.0), 1.0));
    let pad = |n: usize| Item::Pad(&f, &f.pads[n]);
    // These go before any rule, but never below the least for the board.
    assert_eq!(clearance(&rules, pad(0), Item::Track(&hv)), (0.8, "pad".to_owned()));
    assert_eq!(
        clearance(&rules, Item::Track(&hv), pad(1)),
        (0.1, "board setup".to_owned())
    );
    // Less than nothing is no wish.
    let mut without = (*f).clone();
    without.clearance = Some(mm(-0.1));
    without.pads[0].clearance = Some(mm(-0.1));
    let rules = self::rules("", |_| {});
    let asked = clearance(&rules, Item::Pad(&without, &without.pads[0]), Item::Track(&hv));
    assert_eq!(asked, (2.0, "net class 'HV'".to_owned()));
    let ground = wire(GND);
    assert_eq!(
        clearance(&rules, Item::Zone(&fill, None), Item::Track(&ground)),
        (0.5, "zone".to_owned())
    );
}

#[test]
fn net_ties_may_touch_the_nets_they_join() {
    let mut tie = footprint(
        "NT1",
        (0.0, 0.0),
        vec![pad("1", GND, (0.0, 0.0)), pad("2", HV, (2.0, 0.0))],
    );
    tie.net_ties = vec![vec!["1".into(), "2".into()]];
    tie.shapes.push(Shape {
        kind: ShapeKind::Line {
            start: Point::ZERO,
            end: Point::mm(2.0, 0.0),
        },
        width: mm(0.2),
        layer: TOP,
        ..tie.shapes[0].clone()
    });
    let tie = Arc::new(tie);
    let rules = rules("", |board| board.footprints = Arc::new(vec![tie.clone()]));
    let bridge = Item::Shape(&tie.shapes[1], Some(&tie));
    let pads = [Item::Pad(&tie, &tie.pads[0]), Item::Pad(&tie, &tie.pads[1])];
    assert_eq!(clearance(&rules, bridge, pads[1]), (0.0, "net tie".to_owned()));
    assert_eq!(clearance(&rules, pads[0], pads[1]), (0.0, "net tie".to_owned()));
    let other = wire(USB_P);
    assert_eq!(clearance(&rules, bridge, Item::Track(&other)).0, 0.3);
}

#[test]
fn zones_join_pads_as_the_closest_setting_says() {
    let f = footprint("U1", (0.0, 0.0), vec![pad("1", GND, (0.0, 0.0))]);
    let fill = zone("", GND, (0.0, 0.0), 1.0);
    let join = |rules: &Rules| {
        let (join, reason) = rules.join(&f, &f.pads[0], &fill, TOP);
        (join, rules.explain(reason))
    };
    assert_eq!(join(&rules("", |_| {})), (PadJoin::Spokes, "zone".to_owned()));
    let by_footprint = "(rule solid (condition \"A.Type == 'Footprint'\") (constraint zone_connection solid))";
    assert_eq!(
        join(&rules(by_footprint, |_| {})),
        (PadJoin::Solid, "rule 'solid'".to_owned())
    );
}

#[test]
fn rule_areas_forbid_what_they_say() {
    let mut area = zone("quiet", NetId::NONE, (0.0, 0.0), 10.0);
    area.keepout = Some(Keepout {
        vias: true,
        ..Default::default()
    });
    let rules = rules(
        "(rule holes (condition \"A.Type == 'Via'\") (constraint disallow hole))",
        |board| {
            board.zones = Arc::new(vec![Arc::new(area)]);
        },
    );
    let forbidden = |item| rules.forbidden(item).map(|a| rules.explain(a.reason));
    let (inside, outside) = (
        via(GND, ViaKind::Through, (5.0, 5.0)),
        via(GND, ViaKind::Through, (15.0, 5.0)),
    );
    let wire = track(GND, TOP, (1.0, 1.0), (9.0, 1.0));
    assert_eq!(forbidden(Item::Via(&inside)).as_deref(), Some("rule area 'quiet'"));
    assert_eq!(forbidden(Item::ViaHole(&inside)).as_deref(), Some("rule 'holes'"));
    assert_eq!(forbidden(Item::Via(&outside)), None);
    assert_eq!(forbidden(Item::Track(&wire)), None);
}

#[test]
fn assertions_that_fail_are_listed() {
    let rules = rules("(rule thick (constraint assertion \"A.Width >= 0.3mm\"))", |_| {});
    let track = wire(GND);
    let failed = rules.failed_assertions(Item::Track(&track));
    assert_eq!(failed.len(), 1);
    assert_eq!(rules.assertion(failed[0].reason), Some("A.Width >= 0.3mm"));
}

#[test]
fn text_and_other_drawings_follow_the_limits_of_silkscreen() {
    let rules = rules("", |_| {});
    let shape = &footprint("U1", (0.0, 0.0), Vec::new()).shapes[0];
    let ask = |layer| {
        rules
            .ask(Constraint::TextHeight, Item::Shape(shape, None), None, Some(layer))
            .min
    };
    assert_eq!((ask(SILK), ask(TOP)), (Some(mm(0.8)), None));
}

#[test]
fn rules_look_into_the_areas_and_courtyards_they_name() {
    let rules = rules(
        r#"(rule area (condition "A.intersectsArea('Quiet*')") (constraint clearance (min 1mm)))
        (rule part (condition "!(A.Type == 'Via') && B.insideCourtyard('U1')") (constraint clearance (min 1mm)))
        (rule way (condition "A.fromTo('U1-*', 'U2-*')") (constraint length (max 9mm)))"#,
        |_| {},
    );
    let area = |name| rules.look_into(Item::Zone(&zone(name, GND, (0.0, 0.0), 1.0), None));
    assert!(area("Quiet corner") && !area("Loud"));
    let part = |name| rules.look_into(Item::Footprint(&footprint(name, (0.0, 0.0), Vec::new())));
    assert!(part("U1") && !part("U2"));
    // Lengths are for whole nets anyway.
    assert!(!rules.depend_on_ways());
}

#[test]
fn the_ends_of_a_way_are_named_by_part_or_by_pad() {
    let part = footprint("U1", (0.0, 0.0), Vec::new());
    let pin = pad("2", GND, (0.0, 0.0));
    let is_meant = |written| crate::facts::is_pad_meant(&part, &pin, written);
    assert!(["U1", "u1-2", "U1-*", "U?-2", "*", "*2"].into_iter().all(is_meant));
    assert!(!["U", "U12", "U2-*", "U1-3", "X*", ""].into_iter().any(is_meant));
}

#[test]
fn rules_that_cannot_do_their_work_are_named() {
    let rules = rules(
        r#"(rule fine (condition "A.NetClass == 'HV' && A.insideArea('Quiet*')") (constraint clearance (min 1mm)))
        (rule typo (condition "A.NetClass == 'HVV' || B.insideArea('Loud')") (constraint clearance (min 1mm)))
        (rule far (condition "A.insideCourtyard('U9') || A.fromTo('U9', 'U1')") (constraint length (max 1mm)))
        (rule way (condition "A.fromTo('U1-*', 'U2-*')") (constraint length (max 9mm)))
        (rule hv (condition "A.NetClass == 'HV' && A.fromTo('U1-*', 'U2-*')") (constraint length (max 9mm)))"#,
        |board| {
            let part = |name, at, net| Arc::new(footprint(name, at, vec![pad("1", net, (0.0, 0.0))]));
            board.footprints = Arc::new(vec![
                part("U1", (0.0, 0.0), GND),
                part("U2", (10.0, 0.0), GND),
                part("U1", (0.0, 5.0), HV),
            ]);
            board.zones = Arc::new(vec![Arc::new(zone("Quiet corner", GND, (0.0, 0.0), 1.0))]);
        },
    );
    let names = rules.unknown_names();
    let names: Vec<(&str, &str)> = names.iter().map(|(rule, name)| (*rule, &**name)).collect();
    assert_eq!(names, [("far", "U9"), ("typo", "HVV"), ("typo", "Loud")]);
    // Nothing joins the two pads of the first net, and the other net has one end alone.
    assert_eq!(rules.nets_without_a_way(), [("way", GND)]);
}
