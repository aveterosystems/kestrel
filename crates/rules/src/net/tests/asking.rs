use super::*;
use crate::Item;

#[test]
fn another_rule_that_decides_is_named() {
    let source = r#"(version 1)
(rule "GND" (condition "A.NetName == 'GND'") (constraint track_width (min 0.3mm)))
(rule all (constraint track_width (min 0.5mm)))"#;
    let (after, notes) = changed(&rules(source), GND, |net| net.track_width.min = Some(mm(0.4))).unwrap();
    assert_eq!(
        notes,
        ["Rule all comes later in the file and decides the track width of GND."]
    );
    let found = after.in_force(GND, Constraint::TrackWidth, None);
    assert_eq!(found.min, Some((mm(0.5), Origin::Rule("all".into()))));
    assert_eq!(found.usual, Some((mm(0.25), Origin::Class("Default".into()))));
}

#[test]
fn a_class_is_named_alone_although_it_leaves_values_to_the_default_one() {
    let rules = rules_on("", |board| {
        let power = NetClass {
            name: "Power".into(),
            track_width: Some(mm(0.6)),
            ..NetClass::default()
        };
        let place = board.classes.len() as u32;
        Arc::make_mut(&mut board.classes).push(power);
        Arc::make_mut(&mut board.nets)[GND.0 as usize].class = place;
    });
    let usual = |constraint| rules.in_force(GND, constraint, None).usual.map(|(_, origin)| origin);
    assert_eq!(usual(Constraint::TrackWidth), Some(Origin::Class("Power".into())));
    assert_eq!(usual(Constraint::ViaDiameter), Some(Origin::Class("Default".into())));
}

#[test]
fn a_rule_about_a_place_is_named_where_it_has_copper() {
    let source = "(version 1)\n(rule bga (condition \"A.insideArea('BGA')\") (constraint track_width (min 0.1mm)))";
    let on = |change: fn(&mut Board)| {
        let rules = rules_on(source, |board| {
            Arc::make_mut(&mut board.zones).push(Arc::new(zone("BGA", NetId::NONE, (0.0, 0.0), 5.0)));
            change(board);
        });
        changed(&rules, GND, |net| net.track_width = at_least(0.4)).unwrap().1
    };
    assert_eq!(on(|_| {}), Vec::<String>::new());
    let notes = on(|board| Arc::make_mut(&mut board.tracks).push(track(GND, TOP, (1.0, 1.0), (2.0, 1.0))));
    assert_eq!(notes, ["Rule bga decides for some of the copper of GND."]);
}

#[test]
fn the_larger_of_two_clearances_stands_later() {
    let empty = rules("");
    let (a, _) = changed(&empty, GND, |net| net.clearance = at_least(3.0)).unwrap();
    let (b, notes) = changed(&a, USB_P, |net| net.clearance = at_least(2.0)).unwrap();
    assert_eq!(notes, Vec::<String>::new());
    let first = |rules: &Rules| rules.source().find("USB_P").unwrap() < rules.source().find("GND").unwrap();
    assert!(first(&b));
    // The other way round once the figures are.
    let (c, notes) = changed(&b, GND, |net| net.clearance = at_least(1.0)).unwrap();
    assert!(!first(&c), "{}", c.source());
    assert_eq!(notes, ["GND keeps 1 mm from net class HV too, which asks for 2 mm."]);
}

#[test]
fn figures_that_make_no_sense_are_refused() {
    let rules = rules("(version 1)\n(rule wide (condition \"A.NetClass == 'HV'\") (constraint track_width (min 1mm)))");
    let no = |change: fn(&mut NetRules), why: &str| {
        let error = refused(&rules, HV, change);
        assert!(error.contains(why), "{error}");
    };
    no(
        |n| {
            n.length = NetRange {
                max: Some(mm(1.0)),
                ..at_least(2.0)
            }
        },
        "minimum, 2 mm, is over the maximum, 1 mm",
    );
    no(
        |n| {
            n.track_width = NetRange {
                usual: Some(mm(1.0)),
                ..at_least(2.0)
            }
        },
        "is over the usual one, 1 mm",
    );
    no(
        |n| n.track_width = at_least(0.1),
        "Track width 0.1 mm is below the board's 0.2 mm",
    );
    no(
        |n| n.clearance = at_least(0.05),
        "Clearance 0.05 mm is below the board's 0.1 mm",
    );
    no(|n| n.track_width = usual(0.5), "below the minimum of rule wide, 1 mm");
    no(|n| n.via_hole = usual(0.0), "Via hole must be above 0");
    no(
        |n| (n.via_diameter, n.via_hole) = (usual(0.6), usual(0.6)),
        "must be smaller than the via",
    );
    no(
        |n| (n.via_diameter, n.via_hole) = (usual(0.6), usual(0.5)),
        "Annular ring 0.05 mm is below 0.1 mm",
    );
    no(|n| n.join = Some(PadJoin::SpokesOnHoles), "through-hole pads only");
    no(
        |n| n.layers_off = [TOP, MIDDLE, BOTTOM].into_iter().collect(),
        "Leave one on",
    );
    no(|n| n.routing.priority = 101, "0 to 100");
    let neck = |width, longest| Some(NeckDown { width, longest });
    no(
        |n| {
            n.routing.neck = Some(NeckDown {
                width: mm(0.1),
                longest: mm(1.0),
            })
        },
        "Neck-down width 0.1 mm is below",
    );
    no(
        |n| {
            n.routing.neck = Some(NeckDown {
                width: mm(1.0),
                longest: mm(1.0),
            })
        },
        "must be below the track width, 1 mm",
    );
    no(
        |n| {
            n.routing.neck = Some(NeckDown {
                width: mm(0.5),
                longest: 0,
            })
        },
        "length must be above 0",
    );
    // Each at its limit.
    for change in [
        (|n| {
            n.track_width = NetRange {
                usual: Some(mm(1.0)),
                max: Some(mm(1.0)),
                ..at_least(1.0)
            }
        }) as fn(&mut NetRules),
        |n| n.track_width = at_least(0.2),
        |n| n.clearance = at_least(0.1),
        |n| (n.via_diameter, n.via_hole) = (usual(0.6), usual(0.4)),
        |n| n.layers_off = [TOP, MIDDLE].into_iter().collect(),
        |n| n.routing.priority = 100,
    ] {
        changed(&rules, HV, change).unwrap();
    }
    let (after, _) = changed(&rules, HV, |n| n.routing.neck = neck(mm(0.2), 1)).unwrap();
    assert!(after.source().contains("(rule \"HV, neck-down\""));
}

#[test]
fn a_neck_down_is_only_told_to_kicad_where_a_width_is_asked_for() {
    let neck = NeckDown {
        width: mm(0.2),
        longest: mm(1.0),
    };
    let (plain, _) = changed(&rules(""), GND, |net| net.routing.neck = Some(neck)).unwrap();
    assert_eq!(plain.source(), "");
    let (wide, _) = changed(&plain, GND, |net| net.track_width = at_least(0.5)).unwrap();
    let end = r#"(rule "GND, neck-down"
  (condition "A.NetName == 'GND' && A.intersectsCourtyard('*')")
  (constraint track_width (min 0.2mm)))
"#;
    assert!(wide.source().ends_with(end), "{}", wide.source());
    // Here it is not a rule but a check of its own.
    let part = footprint("U1", (0.0, 0.0), vec![pad("1", GND, (0.0, 0.0))]);
    let board = Board {
        footprints: Arc::new(vec![Arc::new(part)]),
        ..wide.board().clone()
    };
    let there = track(GND, TOP, (0.0, 0.0), (1.0, 0.0));
    let least = |rules: &Rules| {
        rules
            .ask(Constraint::TrackWidth, Item::Track(&there), None, Some(TOP))
            .min
    };
    assert_eq!(least(&wide.after(&board)), Some(mm(0.5)));
    assert_eq!(
        least(&wide.after(&Board {
            net_routing: Arc::default(),
            ..board
        })),
        Some(mm(0.2))
    );
    let (off, _) = changed(&wide, GND, |net| net.routing.neck = None).unwrap();
    assert!(!off.source().contains("neck"));
}

#[test]
fn layers_and_joins_say_who_decides() {
    let source =
        "(version 1)\n(rule low (layer \"B.Cu\") (condition \"A.NetClass == 'HV'\") (constraint disallow track))";
    let (rules, _) = changed(&rules(source), HV, |net| {
        net.layers_off.insert(MIDDLE);
        net.join = Some(PadJoin::Solid);
    })
    .unwrap();
    assert_eq!(rules.layer_off(HV, TOP), None);
    assert_eq!(rules.layer_off(HV, MIDDLE), Some(Origin::Net));
    assert_eq!(rules.layer_off(HV, BOTTOM), Some(Origin::Rule("low".into())));
    assert_eq!(rules.layers_for(HV), [TOP].into_iter().collect());
    assert_eq!(rules.layers_for(GND).iter().count(), 3);
    assert_eq!(rules.join_in_force(HV), Some((PadJoin::Solid, Origin::Net)));
    assert_eq!(rules.join_in_force(GND), None);
    let mut board = rules.board().clone();
    Arc::make_mut(&mut board.zones).push(Arc::new(zone("", GND, (0.0, 0.0), 5.0)));
    assert_eq!(
        rules.after(&board).join_in_force(GND),
        Some((PadJoin::Spokes, Origin::Area))
    );
}
