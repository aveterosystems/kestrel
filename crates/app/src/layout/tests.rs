use serde_json::json;

use crate::layout::{
    BUILT_IN, DropMove, FOOT, Frame, Gap, Layout,
    Panel::{self, *},
    Panes, Part, Rect, Side, TableTab,
    arrange::STATUS,
    built_in,
    saved::before_assistant,
};

const WIN: (f32, f32) = (1480., 872.);

fn frame(layout: &Layout) -> Frame {
    layout.arrange(WIN, Panes::Both)
}

/// Two panels on the left, for the tests of moving panels about.
fn two_on_the_left() -> Layout {
    Layout {
        zones: [vec![History, Browse], vec![Props, Simulation], vec![Tables]],
        tabs: [Simulation].into(),
        hidden: [].into(),
        ..built_in("Two sides")
    }
}

/// Every panel sits in exactly one place, whatever has been done to the layout.
fn check(layout: &Layout) {
    let mut all: Vec<Panel> = layout.zones.concat();
    all.sort();
    assert_eq!(all, Panel::ALL);
    for z in &layout.zones {
        assert!(z.first().is_none_or(|p| !layout.tabs.contains(p)), "{layout:?}");
    }
    let f = frame(layout);
    for (i, (p, _, a)) in f.panels.iter().enumerate() {
        assert!(a.w > 0. && a.h > 0. && a.right() <= WIN.0 && a.bottom() <= WIN.1 - STATUS + 0.01);
        for (q, _, b) in &f.panels[i + 1..] {
            let apart = a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y;
            assert!(apart, "{p:?} {a:?} covers {q:?} {b:?}");
        }
    }
}

#[test]
fn the_standard_layout_has_every_panel_on_the_right() {
    let f = frame(&Layout::default());
    // Two share the height, and the third is folded to its header under them.
    assert_eq!(f.panel(Browse), Some(Rect::new(1204., 42., 270., 376.)));
    assert_eq!(f.panel(Props), Some(Rect::new(1204., 424., 270., 376.)));
    assert_eq!(f.panel(Simulation), Some(Rect::new(1204., 806., 270., 36.)));
    assert_eq!((f.stage.x, f.stage.right()), (6., 1198.));
}

#[test]
fn two_sides_match_the_mockup_to_the_pixel() {
    // Read off the mockup at 1480 by 872, with both sides made the same width. The two drawings share the middle panel, a line apart.
    let f = frame(&built_in("Two sides"));
    assert_eq!(f.panel(Browse), Some(Rect::new(6., 42., 270., 800.)));
    assert_eq!(f.panel(Props), Some(Rect::new(1204., 42., 270., 800.)));
    assert_eq!(
        f.panes,
        [Rect::new(282., 78., 457.5, 764.), Rect::new(740.5, 78., 457.5, 764.)]
    );
    assert_eq!(f.panel(Tables), None);
}

#[test]
fn each_drawing_gives_up_the_bottom_of_itself_for_its_strip() {
    let mut f = frame(&built_in("Two sides"));
    f.make_feet([true, true]);
    assert_eq!(
        f.feet,
        [
            Rect::new(282., 842. - FOOT, 457.5, FOOT),
            Rect::new(740.5, 842. - FOOT, 457.5, FOOT)
        ]
    );
    assert_eq!(f.panes[0], Rect::new(282., 78., 457.5, 764. - FOOT));
    // The line between them runs on down between the strips.
    let line = f.gaps.iter().find(|(g, _)| *g == Gap::Split).map(|(_, r)| r.bottom());
    assert_eq!(line, Some(842.));
}

#[test]
fn stacked_drawings_each_keep_their_strip_under_them_and_one_without_gives_nothing() {
    let mut f = Layout {
        stack: true,
        ..Layout::default()
    }
    .arrange(WIN, Panes::Both);
    let upper = f.panes[0];
    f.make_feet([false, true]);
    assert_eq!((f.panes[0], f.feet[0]), (upper, Rect::default()));
    assert_eq!(f.panes[1].bottom(), f.feet[1].y);
    assert_eq!(f.feet[1].bottom(), 842.);
}

#[test]
fn a_side_that_is_off_gives_its_room_to_the_drawings() {
    let f = frame(&built_in("Focus"));
    assert!(f.panels.is_empty());
    assert_eq!((f.stage.x, f.stage.w), (6., 1468.));
}

#[test]
fn random_moves_never_lose_a_panel_or_overlap() {
    let mut seed = 7u32;
    let mut roll = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize % n
    };
    let mut layout = Layout::default();
    for _ in 0..4000 {
        let p = Panel::ALL[roll(Panel::ALL.len())];
        match roll(9) {
            0 | 1 => layout.move_to(p, Side::ALL[roll(3)], roll(6)),
            2 | 3 => {
                let to = Panel::ALL[roll(Panel::ALL.len())];
                if to != p {
                    layout.join(p, to);
                }
            }
            4 => layout.take_out(p),
            5 => layout.nudge(p, roll(2) == 0),
            6 => layout.show(p, roll(3) > 0),
            7 => layout.toggle_fold(p),
            _ => {
                let f = frame(&layout);
                let (x, y) = (roll(1480) as f32, roll(872) as f32);
                if let Some(d) = layout.spot(p, &f, x, y) {
                    layout.apply(p, d.go);
                }
            }
        }
        check(&layout);
    }
}

#[test]
fn tabs_share_a_spot_and_only_the_front_one_shows() {
    let mut layout = two_on_the_left();
    layout.join(Browse, History);
    assert_eq!(layout.groups(Side::Left), [vec![History, Browse]]);
    assert!(layout.is_seen(Browse) && !layout.is_seen(History));
    layout.bring_up(History);
    assert_eq!(layout.fronts(Side::Left), [History]);
    // The leader leaves, and the next one leads in its place.
    layout.move_to(History, Side::Right, 0);
    assert_eq!(layout.groups(Side::Left), [vec![Browse]]);
    assert_eq!(layout.fronts(Side::Right), [History, Props]);
    layout.join(History, Props);
    layout.take_out(Props);
    assert_eq!(layout.groups(Side::Right), [vec![Simulation, History], vec![Props]]);
}

#[test]
fn panels_move_along_a_side_with_their_tabs() {
    let mut layout = two_on_the_left();
    layout.join(Props, Browse);
    assert_eq!(layout.groups(Side::Left), [vec![History], vec![Browse, Props]]);
    layout.nudge(Props, false);
    assert_eq!(layout.groups(Side::Left), [vec![Browse, Props], vec![History]]);
    layout.nudge(Browse, false);
    assert_eq!(layout.groups(Side::Left), [vec![Browse, Props], vec![History]]);
}

#[test]
fn gaps_stop_at_their_limits_and_a_side_closes_when_pushed_past() {
    let layout = built_in("Two sides");
    let f = frame(&layout);
    let left = Gap::Side(Side::Left);
    assert_eq!(layout.resized(left, &f, 40., 0.).size[0], 310.);
    assert_eq!(layout.resized(left, &f, 900., 0.).size[0], 460.);
    assert_eq!(layout.resized(left, &f, -100., 0.).size[0], 190.);
    assert!(layout.resized(left, &f, -170., 0.).off[0]);
    let shut = Layout {
        off: [true, false, false],
        ..layout.clone()
    };
    assert!(!shut.resized(left, &frame(&shut), 120., 0.).off[0]);
    assert_eq!(layout.resized(Gap::Split, &f, 9000., 0.).split, 0.85);

    let two = two_on_the_left();
    let grown = two.resized(Gap::Panel(Browse), &frame(&two), 0., -500.);
    let g = frame(&grown);
    assert_eq!(g.panel(History).map(|r| r.h.round()), Some(132.));
    assert_eq!(g.panel(Browse).map(|r| r.h.round()), Some(662.));
    let mut back = grown;
    back.reset(Gap::Panel(Browse));
    assert_eq!(frame(&back), frame(&two));
}

#[test]
fn a_header_joins_an_edge_inserts_and_the_middle_does_nothing() {
    let layout = two_on_the_left();
    let f = frame(&layout);
    let head = layout.spot(Browse, &f, 1300., 60.).expect("over a header");
    assert_eq!((head.join, head.go), (true, DropMove::Join(Props)));
    let under = layout.spot(Browse, &f, 1300., 830.).expect("under the panel");
    // Behind the two there.
    assert_eq!((under.join, under.go), (false, DropMove::To(Side::Right, 2)));
    assert_eq!(layout.spot(Browse, &f, 700., 400.), None);
    // Nothing is at the bottom yet, so the whole strip lights up.
    let low = layout.spot(Browse, &f, 700., 820.).expect("the bottom");
    assert_eq!((low.rect.h, low.go), (180., DropMove::To(Side::Bottom, 0)));
    // Its own place is no move at all.
    assert_eq!(layout.spot(Browse, &f, 100., 830.), None);
}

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
            ..before_assistant("Two sides")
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
    // Whoever had closed the left side finds its panel folded.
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
fn the_assistant_joins_the_layouts_nobody_changed() {
    let read = |mut layout: Layout, change: fn(&mut Layout)| {
        change(&mut layout);
        let mut v = serde_json::to_value(&layout).expect("plain data");
        v["version"] = json!(2);
        Layout::read_last(&v)
    };
    for name in BUILT_IN {
        assert_eq!(read(before_assistant(name), |_| ()), built_in(name));
    }
    // It isn't put into an arrangement of the user's own, but is there to be asked for.
    let mut own = read(before_assistant("Standard"), |l| l.move_to(Browse, Side::Left, 0));
    assert!(!own.is_on(Assistant));
    own.show(Assistant, true);
    assert!(!own.is_on(Assistant), "not while it is switched off");
    own.assistant = true;
    assert!(own.is_seen(Assistant));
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
    // A panel the file has never heard of starts hidden.
    let l = Layout::read(&json!({"zones": [["layers"], ["props"], ["tables"]], "hidden": []}));
    assert!(!l.is_on(History) && l.is_on(Props));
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
fn a_small_window_keeps_room_for_the_drawings() {
    let l = Layout {
        size: [460., 520., 900.],
        dock: Some(TableTab::Nets),
        ..Default::default()
    };
    let f = l.arrange((900., 560.), Panes::Both);
    assert!(f.stage.w >= 299. && f.panes[0].h >= 100., "{f:?}");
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
