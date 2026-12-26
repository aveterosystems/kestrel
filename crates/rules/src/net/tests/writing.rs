use super::*;

#[test]
fn every_setting_is_written_as_kicad_has_it_and_comes_back() {
    let (rules, notes) = changed(&rules(""), GND, |net| {
        net.track_width = NetRange {
            min: Some(mm(0.3)),
            usual: Some(mm(0.5)),
            max: Some(1_234_567),
        };
        net.via_diameter = usual(0.8);
        net.via_hole = usual(0.4);
        net.clearance = at_least(2.0);
        net.length = NetRange {
            max: Some(mm(40.0)),
            ..at_least(10.0)
        };
        net.via_count.max = Some(4);
        net.layers_off.insert(BOTTOM);
        net.join = Some(PadJoin::Spokes);
        net.spoke_gap = at_least(0.3);
        net.spoke_width = usual(0.6);
    })
    .unwrap();
    assert_eq!(notes, Vec::<String>::new());
    assert_eq!(
        rules.source(),
        r#"(version 1)

(rule "GND"
  (condition "A.NetName == 'GND'")
  (constraint track_width (min 0.3mm) (opt 0.5mm) (max 1.234567mm))
  (constraint via_diameter (opt 0.8mm))
  (constraint hole_size (opt 0.4mm))
  (constraint clearance (min 2mm))
  (constraint length (min 10mm) (max 40mm))
  (constraint via_count (max 4))
  (constraint thermal_relief_gap (min 0.3mm))
  (constraint thermal_spoke_width (opt 0.6mm))
  (constraint zone_connection thermal_reliefs))

(rule "GND, not on B.Cu"
  (layer "B.Cu")
  (condition "A.NetName == 'GND'")
  (constraint disallow track))
"#
    );
    let (rules, _) = changed(&rules, GND, |net| *net = NetRules::default()).unwrap();
    assert_eq!(rules.source(), "(version 1)\n");
}

const MIXED: &str = r#"(version 1)
# The house rules.
(rule hv   (condition "A.NetClass == 'HV'")
	(constraint clearance (min 3mm)) (constraint track_width (min 1mm)))

(rule mine (condition "A.NetName=='GND'") # not a comment here
"#;

#[test]
fn a_hash_inside_a_line_is_no_comment() {
    // So KiCad reads it, and such a file is broken.
    let rules = Rules::new(&with_source(MIXED), &DesignSettings::default(), no_text);
    assert!(!rules.problems().is_empty());
    let error = rules.change_nets(&[(
        GND,
        NetRules {
            clearance: at_least(1.0),
            ..Default::default()
        },
    )]);
    assert!(error.unwrap_err().starts_with("The rule file has a mistake on line"));
    // What does not go there can still be changed.
    let mut settings = rules.net_rules(GND);
    settings.routing.priority = 7;
    assert_eq!(
        rules.change_nets(&[(GND, settings)]).unwrap().custom_rules.as_deref(),
        Some(MIXED)
    );
}

fn with_source(source: &str) -> Board {
    Board {
        custom_rules: Some(source.into()),
        ..board()
    }
}

const OWN: &str = r#"(version 1)

# The house rules.
(rule hv   (condition "A.NetClass == 'HV'")
	(constraint clearance (min 3mm)))

(rule "ground, wide" (condition "A.NetName=='GND'")
    # because of the motor
    (constraint track_width (min 1mm) (opt 2mm))
    (constraint clearance (min 0.5mm)))
(rule bga (condition "A.insideArea('BGA')") (constraint track_width (min 0.1mm)))
"#;

#[test]
fn a_rule_that_somebody_wrote_is_changed_where_it_stands() {
    let before = rules(OWN);
    assert_eq!(before.net_rules(GND).track_width.usual, Some(mm(2.0)));
    let (after, _) = changed(&before, GND, |net| net.track_width.usual = Some(mm(1.5))).unwrap();
    assert_eq!(after.source(), OWN.replace("(opt 2mm)", "(opt 1.5mm)"));
    let (after, _) = changed(&before, GND, |net| net.track_width = NetRange::default()).unwrap();
    assert_eq!(
        after.source(),
        OWN.replace("    (constraint track_width (min 1mm) (opt 2mm))\n", "")
    );
    let (after, _) = changed(&before, GND, |net| net.via_diameter = usual(1.0)).unwrap();
    let more = "(constraint clearance (min 0.5mm))\n    (constraint via_diameter (opt 1mm))";
    assert_eq!(after.source(), OWN.replace("(constraint clearance (min 0.5mm))", more));
    let (after, _) = changed(&before, GND, |net| *net = NetRules::default()).unwrap();
    assert!(
        after.source().contains("(min 3mm)))\n\n(rule bga"),
        "{}",
        after.source()
    );
    assert_eq!(
        before
            .change_nets(&[(GND, before.net_rules(GND))])
            .unwrap()
            .custom_rules
            .as_deref(),
        Some(OWN)
    );
}

#[test]
fn a_new_rule_beats_those_of_classes_but_not_those_of_places() {
    let (after, notes) = changed(&rules(OWN), HV, |net| {
        (net.track_width, net.clearance) = (at_least(0.4), at_least(2.5));
    })
    .unwrap();
    let order = |name: &str| after.source().find(&format!("(rule {name}")).unwrap();
    assert!(order("hv") < order("\"HV\"") && order("\"HV\"") < order("bga"));
    let found = after.in_force(HV, Constraint::TrackWidth, None);
    assert_eq!(found.min, Some((mm(0.4), Origin::Net)));
    assert_eq!(
        after.in_force(HV, Constraint::Clearance, None).min,
        Some((mm(2.5), Origin::Net))
    );
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn what_is_not_only_about_one_net_is_left_to_the_user() {
    for rule in [
        r#"(rule a (severity warning) (condition "A.NetName == 'GND'") (constraint clearance (min 1mm)))"#,
        r#"(rule a (layer "F.Cu") (condition "A.NetName == 'GND'") (constraint clearance (min 1mm)))"#,
        r#"(rule a (condition "A.NetName == 'GND'") (constraint clearance (min 1mm)) (constraint skew (max 1mm)))"#,
        r#"(rule a (condition "A.NetName == 'GND'") (constraint length (max 100ps)))"#,
        r#"(rule a (condition "A.NetName == 'GND'") (constraint disallow track))"#,
        r#"(rule a (layer outer) (condition "A.NetName == 'GND'") (constraint disallow track))"#,
        r#"(rule a (condition "A.NetName == 'USB_*'") (constraint clearance (min 1mm)))"#,
        r#"(rule a (condition "A.NetName == '${NET}'") (constraint clearance (min 1mm)))"#,
    ] {
        let source = format!("(version 1)\n{rule}\n");
        let rules = rules_on(&source, |board| {
            Arc::make_mut(&mut board.variables).insert("NET".into(), "GND".into());
        });
        assert_eq!(rules.net_rules(GND), NetRules::default(), "{rule}");
        let (after, _) = changed(&rules, GND, |net| net.via_count.max = Some(2)).unwrap();
        assert!(after.source().starts_with(source.trim_end()), "{rule}");
    }
}

#[test]
fn names_keep_their_signs_and_those_kicad_cannot_tell_apart_are_refused() {
    let named = |name: &str| rules_on("", |board| Arc::make_mut(&mut board.nets)[1].name = name.into());
    for name in [
        "/a b/{slash}C",
        "~{RST}",
        "it's \"so\"",
        r"a\b",
        "µV_Ω",
        "Net-(U1-Pad3)",
    ] {
        let (after, _) = changed(&named(name), GND, |net| net.via_count.max = Some(2)).unwrap();
        assert_eq!(
            after.in_force(GND, Constraint::ViaCount, None).max,
            Some((2, Origin::Net)),
            "{name}"
        );
        assert_eq!(after.in_force(HV, Constraint::ViaCount, None).max, None, "{name}");
    }
    for (name, why) in [
        ("hv", "can't tell hv from HV"),
        ("USB_?", "can't tell USB_? from USB_P"),
        ("${A}", "can't name the net ${A}"),
        (r"a\", r"can't name the net a\"),
    ] {
        let error = refused(&named(name), GND, |net| net.via_count.max = Some(2));
        assert!(error.contains(why), "{error}");
        // What KiCad never sees needs no name there.
        assert!(changed(&named(name), GND, |net| net.routing.priority = 2).is_ok());
    }
}

#[test]
fn several_nets_get_a_rule_each() {
    let rules = rules("");
    let wide = NetRules {
        track_width: at_least(0.4),
        ..Default::default()
    };
    let done = rules.change_nets(&[(GND, wide.clone()), (HV, wide.clone())]).unwrap();
    let after = rules.with(done.custom_rules.as_deref().unwrap(), &done.net_routing);
    assert_eq!(
        [GND, HV, USB_P].map(|net| after.net_rules(net).asks_for(Constraint::TrackWidth)),
        [true, true, false]
    );
}

#[test]
fn settings_follow_a_net_to_its_new_name_and_stay_when_it_is_gone() {
    let (rules, _) = changed(&rules(OWN), GND, |net| {
        net.layers_off.insert(TOP);
        net.routing.priority = 9;
    })
    .unwrap();
    let mut board = rules.board().clone();
    rename_nets(&mut board, &[("GND".into(), "it's".into())]);
    Arc::make_mut(&mut board.nets)[1].name = "it's".into();
    let after = rules.after(&board);
    assert_eq!(after.net_rules(GND), rules.net_rules(GND));
    assert!(
        after
            .source()
            .contains("(rule \"ground, wide\" (condition \"A.NetName == 'it\\\\'s'\")"),
        "{}",
        after.source()
    );
    assert!(after.source().contains("(rule \"it's, not on F.Cu\""));
    assert_eq!(after.nets_gone(), Vec::<Arc<str>>::new());

    Arc::make_mut(&mut board.nets)[1].name = "other".into();
    let after = rules.after(&board);
    assert_eq!(after.nets_gone(), ["it's".into()]);
    let clean = after.without_net("it's").unwrap();
    assert!(clean.net_routing.is_empty());
    assert!(!clean.custom_rules.unwrap().contains("it's"));
}

#[test]
fn two_nets_can_change_names_and_a_net_with_settings_keeps_its_own() {
    let (rules, _) = changed(&rules(""), GND, |net| net.via_count.max = Some(1)).unwrap();
    let (rules, _) = changed(&rules, HV, |net| {
        (net.via_count.max = Some(2), net.routing.priority = 5).0
    })
    .unwrap();
    let mut board = rules.board().clone();
    rename_nets(&mut board, &[("GND".into(), "HV".into()), ("HV".into(), "GND".into())]);
    let after = rules.after(&board);
    assert_eq!(
        [GND, HV].map(|net| after.net_rules(net).via_count.max),
        [Some(2), Some(1)]
    );
    assert_eq!([GND, HV].map(|net| after.net_rules(net).routing.priority), [5, 0]);
    let mut board = rules.board().clone();
    rename_nets(&mut board, &[("GND".into(), "HV".into())]);
    assert_eq!(rules.after(&board).net_rules(HV).via_count.max, Some(2));
}
