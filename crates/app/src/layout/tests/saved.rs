//! Layouts of the settings file, also of older versions.

use super::*;

#[test]
fn a_layout_survives_a_save_and_a_load() {
    let mut l = built_in("Review");
    l.join(History, Browse);
    l.size[0] = 300.;
    l.hidden_tools.insert("via".into());
    l.last_tools.insert("pair".into());
    l.leave_out(Part::Foot, "grid", true);
    let v = serde_json::to_value(&l).expect("plain data");
    assert_eq!(Layout::read(&v), l);
}

#[test]
fn an_older_standard_becomes_the_new_one_and_an_own_arrangement_stays() {
    let old = |change: fn(&mut Layout)| {
        let mut l = Layout {
            tool_names: false,
            ..older("Two sides")
        };
        l.size[1] = 300.;
        l.bring_up(Simulation);
        change(&mut l);
        let mut v = serde_json::to_value(&l).expect("plain data");
        let all = v.as_object_mut().expect("an object");
        for new in ["version", "fold_simulating", "crowded"] {
            all.remove(new);
        }
        (l, v)
    };
    let (_, v) = old(|_| {});
    let l = Layout::read_last(&v);
    let new = Layout::default();
    assert_eq!((&l.zones, &l.fold, &l.hidden), (&new.zones, &new.fold, &new.hidden));
    assert!(l.tool_names && l.size[1] == 300.);
    // Whoever had closed the left side finds its panel closed.
    let (_, v) = old(|l| l.off[0] = true);
    let l = Layout::read_last(&v);
    assert!(!l.is_seen(Browse) && l.is_seen(Props) && l.off == [false; 3]);
    // One panel moved is an arrangement of the user's own.
    let (mine, v) = old(|l| l.move_to(Props, Side::Left, 1));
    assert_eq!(Layout::read_last(&v).zones, mine.zones);
    // Two sides chosen since then stay two.
    let v = serde_json::to_value(built_in("Two sides")).expect("plain data");
    assert_eq!(Layout::read_last(&v), built_in("Two sides"));
}

#[test]
fn a_panel_that_was_nowhere_gets_a_button() {
    let read = |layout: Layout| {
        let mut v = serde_json::to_value(&layout).expect("plain data");
        v["version"] = json!(3);
        Layout::read_last(&v)
    };
    for name in BUILT_IN {
        assert_eq!(read(older(name)), built_in(name));
    }
    // An arrangement of the user's own keeps what was open and where it stands.
    let mut mine = older("Standard");
    mine.move_to(Browse, Side::Left, 0);
    let l = read(mine);
    assert!(l.is_seen(Browse) && !l.is_seen(History) && l.buttons(Side::Right).len() == 4);
    // One whose button was hidden since then stays without.
    let mut bare = Layout::default();
    bare.show(History, false);
    let v = serde_json::to_value(&bare).expect("plain data");
    assert!(!Layout::read_last(&v).is_on(History));
}

#[test]
fn the_assistant_has_a_button_only_while_it_is_switched_on() {
    let mut l = Layout::default();
    l.show(Assistant, true);
    assert!(!l.is_on(Assistant));
    l.assistant = true;
    assert!(l.is_seen(Assistant));
}

#[test]
fn older_and_damaged_layouts_still_open() {
    for v in [
        json!(null),
        json!([]),
        json!({"zones": 4, "size": "wide", "split": {}, "off": [1, 2]}),
        json!({"zones": [["layers", "layers", "minimap"], ["props"]], "tabs": ["layers", 9]}),
        json!({"zones": [[], [], [], ["layers"]], "grow": {"layers": -5.0}, "split": 1e9}),
        // Of before there was one place for the checks and one for the rules.
        json!({"zones": [["health", "layers"], ["props"]], "tabs": ["health"], "front": ["health"], "dock": "rules"}),
        json!({"size": [1e30, -4.0, 0.0], "hidden": ["tables", "nothing"]}),
    ] {
        let l = Layout::read(&v);
        check(&l);
        assert!(l.size[0] <= 460. && l.size[1] >= 230. && l.split <= 0.85, "{v}");
    }
    // A panel the file has never heard of starts closed.
    let l = Layout::read(&json!({"zones": [["layers"], ["props"], ["tables"]], "hidden": []}));
    assert!(l.is_on(History) && !l.is_seen(History) && l.is_seen(Props));
    // The parts tab was renamed, and one left out stays left out.
    let l = Layout::read(&json!({"left_out": ["tables Parts"]}));
    assert!(!l.has(Part::Tables, "Bill of materials") && l.has(Part::Tables, "Parts"));
    // Nets, tracks and vias became one list, which is left out only if all three were.
    let l = Layout::read(&json!({"left_out": ["tables Nets", "tables Tracks", "tables Vias"]}));
    assert!(!l.has(Part::Tables, "List") && l.has(Part::Tables, "Nets"));
    let l = Layout::read(&json!({"left_out": ["tables Nets", "tables Vias"]}));
    assert!(l.has(Part::Tables, "List") && l.left_out.is_empty());
}

#[test]
fn folded_sections_are_kept() {
    let mut l = Layout::default();
    assert!(l.is_section_shut("Cables") && !l.is_section_shut("Surroundings"));
    l.toggle_section("Cables");
    l.toggle_section("Surroundings");
    let l = Layout::read(&serde_json::to_value(&l).unwrap());
    assert!(!l.is_section_shut("Cables") && l.is_section_shut("Surroundings"));
    // Back where it began, there is nothing to keep.
    let mut back = l;
    back.toggle_section("Cables");
    back.toggle_section("Surroundings");
    assert_eq!(back, Layout::default());
}

#[test]
fn what_is_left_out_of_one_place_stays_in_another() {
    let mut l = Layout::default();
    l.leave_out(Part::Tables, "Parts", true);
    l.leave_out(Part::Foot, "grid", true);
    assert!(!l.has(Part::Tables, "Parts") && l.has(Part::Properties, "Parts"));
    l.show_all(Part::Tables);
    assert!(l.has(Part::Tables, "Parts") && !l.has(Part::Foot, "grid"));
    l.leave_out(Part::Foot, "grid", false);
    assert_eq!(l, Layout::default());
}
