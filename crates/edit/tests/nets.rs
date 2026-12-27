//! Net classes and colours of nets, changed as a user would, with the way back.

use std::sync::Arc;

use ecad_edit::{Command, Error, History, NetEdit};
use ecad_model::{Board, ClassPattern, ClassSettings, Net, NetClass, NetSettings, Nm, mm};

fn class(name: &str, priority: i64, clearance: Option<Nm>) -> ClassSettings {
    let values = NetClass {
        name: name.into(),
        clearance,
        ..Default::default()
    };
    ClassSettings::new(values, priority)
}

/// `/A` and `/B` in no class, `/USB_P` in Fast by a pattern and `/PWR` in Power by a label.
fn board() -> Board {
    let mut nets = NetSettings {
        patterns: vec![ClassPattern {
            pattern: "/USB*".into(),
            class: "Fast".into(),
        }],
        assigned: [("/PWR".into(), vec!["Power".into()])].into(),
        ..Default::default()
    };
    nets.classes[0].values = NetClass {
        name: "Default".into(),
        clearance: Some(mm(0.2)),
        track_width: Some(mm(0.2)),
        via_size: Some(mm(0.6)),
        via_drill: Some(mm(0.3)),
        ..Default::default()
    };
    nets.classes.push(class("Fast", 0, Some(mm(0.15))));
    nets.classes.push(class("Power", 1, Some(mm(0.5))));
    let net = |name: &str| Net {
        name: name.into(),
        class: 0,
    };
    let mut board = Board {
        nets: Arc::new(["", "/A", "/B", "/USB_P", "/PWR"].map(net).into()),
        net_settings: Arc::new(nets),
        ..Default::default()
    };
    board.settle_classes();
    board
}

fn classes(history: &History) -> Vec<&str> {
    let board = history.board();
    let class = |net: &Net| &*board.classes[net.class as usize].name;
    board.nets[1..].iter().map(class).collect()
}

fn move_to(nets: &[&str], class: &str) -> Command {
    Command::Nets(NetEdit::Move {
        nets: nets.iter().map(|&net| net.into()).collect(),
        class: class.into(),
    })
}

fn changed(history: &History, name: &str, change: impl FnOnce(&mut ClassSettings)) -> Command {
    let mut class = history.board().net_settings.class(name).unwrap().clone();
    change(&mut class);
    Command::Nets(NetEdit::Class(Box::new(class)))
}

fn named(name: &str) -> Box<ClassSettings> {
    let values = NetClass {
        name: name.into(),
        ..NetClass::default()
    };
    Box::new(ClassSettings::new(values, 0))
}

#[test]
fn nets_move_to_classes_by_name_and_back() {
    let mut history = History::new(board());
    let outcome = history.apply(&move_to(&["/A", "/B"], "Power")).unwrap();
    assert!(outcome.change.reclassed && !outcome.change.recoloured);
    assert_eq!(classes(&history), ["Power", "Power", "Fast", "Power"]);
    history.apply(&move_to(&["/A"], "Fast")).unwrap();
    assert_eq!(classes(&history), ["Fast", "Power", "Fast", "Power"]);
    // The name goes, and nothing else puts it in a class.
    history.apply(&move_to(&["/B"], "Default")).unwrap();
    assert_eq!(classes(&history), ["Fast", "Default", "Fast", "Power"]);
    assert_eq!(history.board().net_settings.patterns.len(), 2);
    history.go_to(0);
    assert_eq!(classes(&history), ["Default", "Default", "Fast", "Power"]);
    history.go_to(3);
    assert_eq!(classes(&history), ["Fast", "Default", "Fast", "Power"]);
}

#[test]
fn a_pattern_or_a_label_still_counts_after_a_move() {
    let mut history = History::new(board());
    history.apply(&move_to(&["/USB_P", "/PWR"], "Default")).unwrap();
    assert_eq!(classes(&history), ["Default", "Default", "Fast", "Power"]);
    history.apply(&move_to(&["/USB_P"], "Power")).unwrap();
    assert_eq!(classes(&history)[2], "Fast, Power");
    // It is in there already.
    assert!(history.apply(&move_to(&["/PWR"], "Power")).unwrap().change.is_empty());
}

#[test]
fn a_new_class_counts_first_and_a_removed_one_leaves_nothing() {
    let mut history = History::new(board());
    history.apply(&Command::Nets(NetEdit::AddClass(named(" RF ")))).unwrap();
    history.apply(&move_to(&["/USB_P"], "RF")).unwrap();
    assert_eq!(classes(&history)[2], "RF, Fast");
    let remove = |name: &str| Command::Nets(NetEdit::RemoveClass(name.into()));
    history.apply(&remove("Fast")).unwrap();
    assert_eq!(classes(&history)[2], "RF");
    history.apply(&remove("RF")).unwrap();
    assert_eq!(classes(&history)[2], "Default");
    assert!(history.board().net_settings.patterns.is_empty());
    assert!(history.apply(&remove("Default")).is_err());
    assert!(history.apply(&remove("RF")).is_err());
}

#[test]
fn a_renamed_class_keeps_its_nets_and_checks() {
    let mut start = board();
    Arc::make_mut(&mut start.signal_checks).classes = vec!["Fast".into()];
    let mut history = History::new(start);
    let rename = changed(&history, "Fast", |class| class.values.name = " USB ".into());
    history.apply(&rename).unwrap();
    assert_eq!(classes(&history)[2], "USB");
    assert_eq!(history.board().signal_checks.classes, ["USB".into()]);
    history.undo();
    assert_eq!(classes(&history)[2], "Fast");
    assert_eq!(history.board().signal_checks.classes, ["Fast".into()]);
}

#[test]
fn names_and_values_that_make_no_sense_are_refused() {
    let mut history = History::new(board());
    let set = |name: &str, change: fn(&mut ClassSettings)| changed(&history, name, change);
    let wrong = [
        set("Fast", |c| c.values.name = "power".into()),
        set("Fast", |c| c.values.name = " ".into()),
        set("Fast", |c| c.values.name = "A, B".into()),
        set("Default", |c| c.values.name = "Usual".into()),
        set("Default", |c| c.values.clearance = None),
        set("Fast", |c| c.values.clearance = Some(-1)),
        set("Fast", |c| c.values.track_width = Some(0)),
        set("Fast", |c| c.values.pair_gap = Some(mm(51.0))),
        // Its via is that of the default class.
        set("Fast", |c| c.values.via_drill = Some(mm(0.6))),
        Command::Nets(NetEdit::AddClass(named("DEFAULT"))),
        move_to(&["/A"], "Nowhere"),
    ];
    for command in wrong {
        assert!(matches!(history.apply(&command), Err(Error::Unfit(_))), "{command:?}");
    }
    assert_eq!(history.depth(), 0);
    // The same class may be called the same with other capitals.
    let capitals = changed(&history, "Fast", |c| c.values.name = "FAST".into());
    history.apply(&capitals).unwrap();
    let least = changed(&history, "FAST", |c| {
        c.values.clearance = Some(0);
        c.values.via_drill = Some(mm(0.59));
    });
    history.apply(&least).unwrap();
}

#[test]
fn colours_touch_no_rule_and_go_back_in_one_step_while_they_are_mixed() {
    let mut history = History::new(board());
    let before = history.board().clone();
    let colour = |colour| {
        Command::Nets(NetEdit::Colour {
            nets: vec!["/A".into()],
            colour,
        })
    };
    let change = history.apply(&colour(Some(0xff0000))).unwrap().change;
    assert!(change.recoloured && !change.reclassed);
    for mixed in 1..5 {
        history.apply_more(&colour(Some(mixed))).unwrap();
    }
    assert_eq!(history.depth(), 1);
    assert_eq!(history.board().net_settings.board_colour("/A", "Default"), Some(4));
    assert!(Arc::ptr_eq(&history.board().nets, &before.nets));
    assert!(Arc::ptr_eq(&history.board().classes, &before.classes));
    assert!(history.is_filled());
    history.undo();
    assert!(!history.board().net_settings.has_colours());
    history.redo();
    history.apply(&colour(None)).unwrap();
    assert!(!history.board().net_settings.has_colours());
    let of_class = changed(&history, "Fast", |class| class.board_colour = Some(1));
    assert!(!history.apply(&of_class).unwrap().change.reclassed);
}

#[test]
fn copper_is_old_once_a_clearance_is_other() {
    let mut history = History::new(board());
    assert!(history.is_filled());
    let wider = changed(&history, "Power", |class| class.values.clearance = Some(mm(1.0)));
    history.apply(&wider).unwrap();
    assert!(!history.is_filled());
    history.undo();
    assert!(history.is_filled());
}

#[test]
fn a_net_that_is_only_on_the_schematic_follows_its_class() {
    let mut history = History::new(board());
    history.apply(&move_to(&["/A"], "Fast")).unwrap();
    history.add_nets(vec![("/USB_N".into(), history.board().classes[1].clone())]);
    let rename = changed(&history, "Fast", |class| class.values.name = "USB".into());
    history.apply(&rename).unwrap();
    assert_eq!(classes(&history), ["USB", "Default", "USB", "Power", "USB"]);
    // This goes back to before the net was there.
    history.go_to(0);
    assert_eq!(classes(&history), ["Default", "Default", "Fast", "Power", "Fast"]);
    history.go_to(2);
    assert_eq!(classes(&history), ["USB", "Default", "USB", "Power", "USB"]);
}
