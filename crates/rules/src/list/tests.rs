use std::sync::Arc;

use ecad_model::*;

use super::*;
use crate::sample::*;
use crate::{Constraint, Item, ItemId, NetChange, Reason, Rules};

fn rules(source: &str) -> Rules {
    rules_on(source, |_| {})
}

fn rules_on(source: &str, change: impl FnOnce(&mut Board)) -> Rules {
    let mut board = board();
    board.custom_rules = Some(source.into());
    change(&mut board);
    let rules = Rules::new(&board, &DesignSettings::default(), no_text);
    assert_eq!(rules.problems(), &[], "{source}");
    rules
}

fn after(rules: &Rules, change: NetChange) -> Rules {
    let after = rules.with(change.custom_rules.as_deref().unwrap_or(""), &change.net_routing);
    assert_eq!(after.problems(), &[], "{}", after.source());
    after
}

fn names(rules: &Rules) -> Vec<String> {
    rules.listed().iter().map(|rule| rule.name.to_string()).collect()
}

fn wire(net: NetId) -> Track {
    track(net, TOP, (0.0, 0.0), (1.0, 0.0))
}

/// What the engine asks for between two tracks, which has to be what the grid says.
fn asked(rules: &Rules, a: Item, b: Item) -> f64 {
    to_mm(rules.ask(Constraint::Clearance, a, Some(b), Some(TOP)).least())
}

const TWO: &str = r#"(version 1)

# Mains
(rule hv (condition "A.NetClass == 'HV'") (constraint clearance (min 3mm)))

(rule GND (condition "A.NetName == 'GND'") (constraint track_width (min 0.5mm)))
"#;

#[test]
fn the_strongest_rules_come_first() {
    let rules = rules_on(TWO, |board| {
        let keepout = Keepout {
            tracks: true,
            vias: true,
            ..Keepout::default()
        };
        let area = Zone {
            keepout: Some(keepout),
            ..zone("Antenna", NetId::NONE, (0.0, 0.0), 5.0)
        };
        board.zones = Arc::new(vec![area.into()]);
    });
    assert_eq!(
        names(&rules),
        ["Antenna", "GND", "hv", "HV", "Fast", "Default", "Board limits"]
    );
    let listed = rules.listed();
    assert_eq!(listed[0].forbids, ["tracks", "vias"]);
    assert_eq!((listed[1].kind, listed[2].kind), (RuleKind::Net, RuleKind::Custom));
    assert_eq!((listed[1].can_rise, listed[1].can_sink), (false, true));
    assert_eq!((listed[2].can_rise, listed[2].can_sink), (true, false));
    assert!(!listed[3].can_rise && !listed[3].can_sink);
}

#[test]
fn a_class_made_of_several_is_not_a_rule_of_its_own() {
    let rules = rules_on("", |board| {
        let both = NetClass {
            name: "HV, Fast".into(),
            ..NetClass::default()
        };
        Arc::make_mut(&mut board.classes).push(both);
        Arc::make_mut(&mut board.nets)[1].class = 3;
    });
    assert!(!names(&rules).contains(&"HV, Fast".to_owned()));
    let ground = wire(GND);
    let is_in = |class| rules.covers(Reason::Class(class, crate::ClassPart::Usual), Item::Track(&ground));
    assert_eq!([is_in(0), is_in(1), is_in(2)], [false, true, true]);
}

#[test]
fn a_rule_changes_places_with_its_comment() {
    let before = rules(TWO);
    let change = before.move_rule(0, true).unwrap();
    let after = after(&before, change);
    assert_eq!(names(&after)[..2], ["hv", "GND"]);
    let text = after.source();
    assert!(text.starts_with("(version 1)\n\n(rule GND"), "{text}");
    assert!(text.contains("\n\n# Mains\n(rule hv"), "{text}");
    // And back again.
    let back = after.move_rule(1, false).unwrap();
    assert_eq!(back.custom_rules.as_deref(), Some(TWO));
    assert!(before.move_rule(1, true).is_err() && before.move_rule(0, false).is_err());
}

#[test]
fn a_rule_about_two_things_covers_both() {
    let rules = rules(
        r#"(version 1)
(rule mixed (condition "A.NetClass == 'HV' && B.Type == 'Via'") (constraint clearance (min 1mm)))
(rule not_ground (condition "!(A.NetName == 'GND')") (constraint track_width (min 1mm)))
(rule bottom (layer "B.Cu") (constraint clearance (min 1mm)))"#,
    );
    let covers = |n, item| rules.covers(Reason::Rule(n), item);
    let (hv, ground) = (wire(HV), wire(GND));
    let via = via(GND, ViaKind::Through, (0.0, 0.0));
    let (hv, ground, via) = (Item::Track(&hv), Item::Track(&ground), Item::Via(&via));
    assert_eq!([covers(0, hv), covers(0, ground), covers(0, via)], [true, false, true]);
    // A width says nothing of vias.
    assert_eq!([covers(1, hv), covers(1, ground), covers(1, via)], [true, false, false]);
    assert_eq!([covers(2, hv), covers(2, via)], [false, true]);
}

#[test]
fn classes_keep_what_the_grid_says() {
    let before = rules(TWO);
    let (fast, usual) = (wire(USB_P), wire(GND));
    let (fast, usual) = (Item::Track(&fast), Item::Track(&usual));
    let grid = before.clearance_between(Sides::Classes(2, 0));
    assert_eq!((to_mm(grid.least), grid.is_own), (0.3, false));
    assert_eq!(asked(&before, fast, usual), 0.3);

    let change = before
        .set_clearance_between(Sides::Classes(2, 0), Some(mm(0.45)))
        .unwrap();
    let set = after(&before, change);
    for sides in [Sides::Classes(2, 0), Sides::Classes(0, 2)] {
        let grid = set.clearance_between(sides);
        assert_eq!((to_mm(grid.least), grid.is_own), (0.45, true));
    }
    assert_eq!(asked(&set, fast, usual), 0.45);
    // It is about these two classes only.
    let hv = wire(HV);
    assert_eq!(asked(&set, Item::Track(&hv), usual), 3.0);
    let other = wire(NetId::NONE);
    assert_eq!(
        asked(&set, Item::Track(&other), usual),
        asked(&before, Item::Track(&other), usual)
    );

    // Another value takes the place of the old one, and none leaves the file as it was.
    let change = set.set_clearance_between(Sides::Classes(0, 2), Some(mm(0.5))).unwrap();
    let again = after(&set, change);
    assert_eq!(again.source().matches("(rule").count(), 3);
    let change = again.set_clearance_between(Sides::Classes(2, 0), None).unwrap();
    assert_eq!(change.custom_rules.as_deref(), Some(TWO));
}

#[test]
fn kinds_of_copper_leave_other_classes_alone() {
    let before = rules("");
    let sides = Sides::Kinds(CopperKind::Track, CopperKind::Via);
    assert_eq!(to_mm(before.clearance_between(sides).least), 0.2);
    let change = before.set_clearance_between(sides, Some(mm(0.15))).unwrap();
    let set = after(&before, change);
    assert!(set.source().starts_with("(version 1)"));
    let (ground, hv) = (wire(NetId::NONE), wire(HV));
    let via = via(GND, ViaKind::Through, (0.0, 0.0));
    assert_eq!(asked(&set, Item::Track(&ground), Item::Via(&via)), 0.15);
    assert_eq!(asked(&set, Item::Via(&via), Item::Track(&ground)), 0.15);
    assert_eq!(asked(&set, Item::Track(&hv), Item::Via(&via)), 2.0);
    assert_eq!(to_mm(set.clearance_between(sides).least), 0.15);
    let tracks = Sides::Kinds(CopperKind::Track, CopperKind::Track);
    assert!(!set.clearance_between(tracks).is_own);
}

#[test]
fn a_clearance_that_would_not_count_is_refused() {
    let rules = rules(TWO);
    let limit = rules.set_clearance_between(Sides::Classes(0, 0), Some(mm(0.05)));
    assert_eq!(limit.unwrap_err(), "The board's least clearance is 0.1 mm.");
    let decided = rules
        .set_clearance_between(Sides::Classes(0, 1), Some(mm(2.5)))
        .unwrap_err();
    assert!(decided.starts_with("The rule 'hv' decides this."), "{decided}");
}

#[test]
fn the_trail_leads_to_the_rule_that_holds() {
    let rules = rules_on(TWO, |board| {
        let own = Pad {
            clearance: Some(mm(0.7)),
            ..pad("1", GND, (0.0, 0.0))
        };
        let part = footprint("U1", (0.0, 0.0), vec![own, pad("2", GND, (2.0, 0.0))]);
        board.footprints = Arc::new(vec![Arc::new(part)]);
    });
    let (hv, fast) = (wire(HV), wire(USB_P));
    let pad = |n| ItemId::Pad(0, n).find(rules.board()).unwrap();
    let held = |a, b| {
        let trail = rules.trail(a, b, None).unwrap();
        let from = rules.explain(trail.steps[trail.holds].from);
        assert_eq!(asked(&rules, a, b), to_mm(trail.least));
        assert!(trail.steps[trail.holds].fits);
        (from, trail.steps.len(), to_mm(trail.least))
    };
    // The project's one clearance rule, both classes and the board.
    assert_eq!(held(Item::Track(&hv), pad(1)), ("rule 'hv'".to_owned(), 4, 3.0));
    assert_eq!(
        held(Item::Track(&fast), pad(1)),
        ("net class 'Fast'".to_owned(), 4, 0.3)
    );
    // The setting of a pad comes on top of them.
    assert_eq!(held(Item::Track(&fast), pad(0)), ("pad".to_owned(), 5, 0.7));
    let bottom = track(HV, BOTTOM, (0.0, 0.0), (1.0, 0.0));
    let unruled = |a, b| rules.trail(a, b, None).unwrap_err();
    assert_eq!(unruled(pad(0), pad(1)), Unruled::SameNet);
    assert_eq!(unruled(Item::Track(&bottom), pad(0)), Unruled::Apart);
}
