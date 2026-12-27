//! That a command is one step, and that every step can be taken back.

mod common;

use std::sync::Arc;

use common::compare::*;
use common::dice::Dice;
use common::*;
use ecad_edit::*;
use ecad_model::*;

#[test]
fn a_drag_is_previewed_often_and_is_one_step() {
    let mut h = history();
    let drag = |x: f64| Command::Move {
        items: vec![R1],
        by: Point::mm(x, 0.0),
    };
    for frame in 1..=10 {
        let seen = drag(frame as f64).on(h.board()).unwrap();
        assert_eq!(part(&seen.board, "R1").place.at.x, mm(110.0 + frame as f64));
        assert_eq!(seen.change.changed, [R1]);
    }
    assert_eq!(h.to_undo(), None);
    h.apply(&drag(10.0)).unwrap();
    assert_eq!(h.to_undo(), Some("Move"));
    h.undo().unwrap();
    assert_eq!((h.to_undo(), h.to_redo()), (None, Some("Move")));
    assert!(h.undo().is_none());
}

#[test]
fn doing_nothing_is_no_step() {
    let mut h = history();
    let nothing = [
        Command::Move {
            items: vec![R1],
            by: Point::ZERO,
        },
        Command::Delete { items: vec![J1] },
        Command::Lock {
            items: vec![J1],
            locked: true,
        },
        Command::Move {
            items: vec![],
            by: Point::mm(1.0, 1.0),
        },
    ];
    for command in nothing {
        assert!(h.apply(&command).unwrap().change.is_empty(), "{command:?}");
    }
    assert_eq!(h.to_undo(), None);
}

#[test]
fn nets_of_the_schematic_stay_and_are_no_step() {
    let mut h = history();
    let first = h.board().nets.len();
    let class = NetClass::default();
    let net = |name: &str| (Arc::from(name), class.clone());
    let update = Update {
        nets: vec![net("new")],
        copper: vec![(Item::Track(0), NetId(first as u32))],
        ..Default::default()
    };
    h.apply(&Command::Update(Arc::new(update))).unwrap();
    let version = h.version();
    h.add_nets(vec![net("drawn"), net("new")]);
    let names = |h: &History| -> Vec<String> { h.board().nets[first..].iter().map(|n| n.name.to_string()).collect() };
    assert_eq!((names(&h), h.version()), (vec!["new".into(), "drawn".into()], version));
    h.undo().unwrap();
    assert_eq!(names(&h), ["drawn", "new"]);
    h.redo().unwrap();
    assert_eq!(names(&h), ["new", "drawn"]);
    assert_eq!(h.board().tracks[0].net, NetId(first as u32));
}

#[test]
fn many_short_moves_are_one_step() {
    let mut h = history();
    let before = h.board().clone();
    let shift = |item: Item| Command::Move {
        items: vec![item],
        by: Point::mm(1.0, 0.0),
    };
    let mut versions = vec![h.version()];
    for _ in 0..3 {
        h.apply_more(&shift(R1)).unwrap();
        versions.push(h.version());
    }
    // Each may be what was saved, so none is like another.
    versions.dedup();
    assert_eq!(versions.len(), 4);
    // Something else is a step of its own, and so is the first thing after that.
    h.apply_more(&shift(Item::Track(1))).unwrap();
    h.apply_more(&shift(R1)).unwrap();
    assert_eq!(h.labels().collect::<Vec<_>>(), ["Move R1", "Move track", "Move R1"]);
    assert_eq!(part(h.board(), "R1").place.at.x, mm(114.0));
    let after = h.board().clone();
    let changes = h.go_to(0);
    assert_eq!((changes.len(), h.depth()), (3, 0));
    assert!(changes[2].before.max.x > changes[2].after.max.x);
    assert_same(h.board(), &before);
    assert_eq!(h.go_to(9).len(), 3);
    assert_same(h.board(), &after);
    h.go_to(1);
    assert_eq!(part(h.board(), "R1").place.at.x, mm(113.0));
    assert_eq!(h.labels().count(), 3);
}

#[test]
fn steps_say_what_they_did() {
    let mut h = history();
    let all = vec![R1, J1, Item::Track(0)];
    let locked = false;
    step(
        &mut h,
        Command::Lock {
            items: vec![J1],
            locked,
        },
    );
    let by = Point::mm(1.0, 0.0);
    step(
        &mut h,
        Command::Move {
            items: vec![R1, J1],
            by,
        },
    );
    step(&mut h, Command::Duplicate { items: all.clone(), by });
    step(&mut h, Command::Group { items: all });
    let to = Setting::Width(mm(0.4));
    step(
        &mut h,
        Command::Set {
            items: vec![Item::Track(1)],
            to,
        },
    );
    let labels: Vec<&str> = h.labels().collect();
    let wanted = [
        "Unlock J1",
        "Move 2 parts",
        "Duplicate 3 things",
        "Group",
        "Change track",
    ];
    assert_eq!(labels, wanted);
}

#[test]
fn deleting_and_undoing_carry_the_selection() {
    let mut h = history();
    let done = step(
        &mut h,
        Command::Delete {
            items: vec![Item::Track(0), R1],
        },
    );
    assert_eq!((h.board().tracks.len(), h.board().footprints.len()), (2, 1));
    assert_eq!(done.change.follow(Item::Track(2)), Some(Item::Track(1)));
    assert_eq!(done.change.follow(R1), None);
    let back = h.undo().unwrap();
    assert_eq!(back.follow(Item::Track(1)), Some(Item::Track(2)));
    assert_eq!(back.added, [Item::Track(0), R1]);
}

#[test]
fn any_row_of_changes_can_be_taken_back() {
    let mut dice = Dice(1);
    for _ in 0..30 {
        let mut h = history();
        let start = h.board().clone();
        for _ in 0..30 {
            let command = dice.command(h.board());
            if command.on(h.board()).is_ok() {
                step(&mut h, command);
            }
        }
        while h.undo().is_some() {}
        assert_same(h.board(), &start);
    }
}

/// Needs the corpus: `cargo test --release -- --ignored`.
#[test]
#[ignore]
fn any_row_of_changes_can_be_taken_back_on_real_boards() {
    for (n, path) in (1..).zip(boards()) {
        let mut dice = Dice(n);
        let mut h = History::new(load(&path).board);
        let start = h.board().clone();
        let mut done = Vec::new();
        for _ in 0..20 {
            let command = dice.command(h.board());
            let before = h.board().clone();
            if h.apply(&command).is_ok_and(|o| !o.change.is_empty()) {
                done.push(before);
            }
        }
        let end = h.board().clone();
        for before in done.iter().rev() {
            h.undo().unwrap();
            assert_same(h.board(), before);
        }
        assert_same(h.board(), &start);
        while h.redo().is_some() {}
        assert_same(h.board(), &end);
    }
}

#[test]
fn a_drag_that_also_turns_is_one_step() {
    let mut h = history();
    let start = h.board().clone();
    let commands = [
        Command::Rotate {
            items: vec![R1],
            angle: 90.0,
            about: Pivot::Each,
        },
        Command::Move {
            items: vec![R1],
            by: Point::mm(3.0, 0.0),
        },
    ];
    let mut outcomes: Vec<Outcome> = vec![];
    for command in commands {
        let board = outcomes.last().map_or(h.board(), |o| &o.board);
        let next = command.on(board).unwrap();
        outcomes.push(next);
    }
    let change = h.apply_as_one(&outcomes, "Move");
    assert_eq!(change.changed, [R1]);
    assert_same(h.board(), &outcomes[1].board);
    assert_eq!(h.to_undo(), Some("Move"));
    h.undo().unwrap();
    assert_same(h.board(), &start);
    assert!(h.undo().is_none());
    h.redo().unwrap();
    assert_same(h.board(), &outcomes[1].board);
}

#[test]
fn something_pasted_and_turned_is_one_step() {
    let mut h = history();
    let start = h.board().clone();
    let clipboard = Arc::new(Clipboard::copy(h.board(), &[R1]).unwrap());
    let paste = Command::Paste {
        clipboard,
        by: Point::mm(5.0, 5.0),
    };
    let first = paste.on(h.board()).unwrap();
    let items = first.change.added.clone();
    let turn = Command::Rotate {
        items: items.clone(),
        angle: 90.0,
        about: Pivot::Each,
    };
    let second = turn.on(&first.board).unwrap();
    let change = h.apply_as_one(&[first, second.clone()], "Paste");
    assert_eq!((change.changed, change.removed, change.added), (vec![], vec![], items));
    h.undo().unwrap();
    assert_same(h.board(), &start);
    h.redo().unwrap();
    assert_same(h.board(), &second.board);
}

#[test]
fn the_version_tells_whether_there_is_anything_to_save() {
    let mut h = history();
    let nudge = |x: f64| Command::Move {
        items: vec![R1],
        by: Point::mm(x, 0.0),
    };
    let opened = h.version();
    h.apply(&nudge(1.0)).unwrap();
    let saved = h.version();
    assert_ne!(saved, opened);
    h.undo().unwrap();
    assert_eq!(h.version(), opened);
    h.redo().unwrap();
    assert_eq!(h.version(), saved);
    // A step taken in place of the saved one is not it, however alike.
    h.undo().unwrap();
    h.apply(&nudge(1.0)).unwrap();
    assert_ne!(h.version(), saved);
}

#[test]
fn a_change_of_variants_is_one_step_and_comes_back() {
    let mut h = history();
    let uuid = part(h.board(), "R1").uuid.clone();
    let cheap: Arc<str> = "Cheap".into();
    let left_out = PartVariant {
        name: cheap.clone(),
        do_not_fit: Some(true),
        ..Default::default()
    };
    let variants = Variants {
        list: Arc::new(vec![Variant {
            name: cheap,
            description: "".into(),
        }]),
        parts: Arc::new([(uuid, vec![left_out])].into_iter().collect()),
    };
    // Nothing on the board moves, and still it is a step.
    let change = h.apply(&Command::Variants(variants.clone())).unwrap().change;
    assert!(change.revaried && !change.is_empty());
    assert_eq!(h.to_undo(), Some("Change variants"));
    assert!(h.board().fitted("Cheap").footprints.iter().any(|f| f.flags.do_not_fit));
    h.undo().unwrap();
    assert!(h.board().variants.list.is_empty() && h.board().variants.parts.is_empty());
    h.redo().unwrap();
    assert_eq!(
        (&h.board().variants.list, &h.board().variants.parts),
        (&variants.list, &variants.parts)
    );
}

#[test]
fn settings_of_nets_are_one_step_and_only_rules_make_areas_old() {
    let mut h = history();
    let routing = NetRouting {
        priority: 4,
        ..NetRouting::default()
    };
    let nets = |rules: Option<&str>| {
        Command::NetRules(ecad_rules::NetChange {
            custom_rules: rules.map(Into::into),
            net_routing: Arc::new([("GND".into(), routing.clone())].into()),
            notes: vec![],
        })
    };
    let done = h.apply(&nets(None)).unwrap();
    assert!(done.change.reruled && !done.change.is_only_copper() && h.is_filled());
    assert!(h.apply(&nets(None)).unwrap().change.is_empty());
    h.apply(&nets(Some("(version 1)"))).unwrap();
    assert!(!h.is_filled());
    assert_eq!(h.to_undo(), Some("Change net settings"));
    assert!(h.undo().unwrap().reruled && h.is_filled());
    assert_eq!((h.board().custom_rules.clone(), h.board().net_routing.len()), (None, 1));
    h.undo().unwrap();
    assert!(h.board().net_routing.is_empty());
}

#[test]
fn loads_are_a_step_that_leaves_the_board_as_it_is() {
    let mut h = history();
    let change = h.apply(&Command::Loads(Some("{}".into()))).unwrap().change;
    assert!(change.reloaded && change.keeps_results() && !change.is_empty());
    assert!(h.is_filled());
    assert!(h.undo().unwrap().reloaded);
    assert_eq!(h.board().loads, None);
    h.redo().unwrap();
    assert_eq!(h.board().loads.as_deref(), Some("{}"));
}

#[test]
fn layout_needs_are_a_step_that_leaves_the_board_as_it_is() {
    let mut h = history();
    let said = Command::LayoutNeeds(Some("{}".into()));
    let change = h.apply(&said).unwrap().change;
    assert!(change.asks_other && change.keeps_results() && !change.is_empty());
    assert!(h.is_filled());
    assert_eq!(h.to_undo(), Some("Change layout needs"));
    assert!(h.apply(&said).unwrap().change.is_empty(), "the same again is no step");
    h.undo().unwrap();
    assert_eq!(h.board().layout_needs, None);
    h.redo().unwrap();
    assert_eq!(h.board().layout_needs.as_deref(), Some("{}"));
}
