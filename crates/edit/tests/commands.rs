//! What each command does to a small board, and that every step can be taken back.

mod common;

use std::sync::Arc;

use common::compare::*;
use common::dice::Dice;
use common::*;
use ecad_edit::*;
use ecad_model::*;

fn history() -> History {
    History::new(load(&small()).board)
}

fn part<'a>(b: &'a Board, name: &str) -> &'a Footprint {
    b.footprints.iter().find(|f| f.reference() == name).unwrap()
}

const R1: Item = Item::Footprint(0);
const J1: Item = Item::Footprint(1);

/// Applies a command, and checks that undoing and redoing it gives the very same boards.
fn step(h: &mut History, command: Command) -> Outcome {
    let before = h.board().clone();
    let outcome = h.apply(&command).unwrap_or_else(|e| panic!("{command:?}: {e}"));
    let after = h.board().clone();
    if !outcome.change.is_empty() {
        let back = h.undo().unwrap();
        assert_same(h.board(), &before);
        assert_eq!((back.before, back.after), (outcome.change.after, outcome.change.before));
        assert_eq!(h.redo().unwrap(), outcome.change);
    }
    assert_same(h.board(), &after);
    outcome
}

#[test]
fn moving_leaves_locked_items_and_says_so() {
    let mut h = history();
    let items = all_items(h.board());
    let old = h.board().clone();
    let done = step(
        &mut h,
        Command::Move {
            items,
            by: Point::mm(1.0, 2.0),
        },
    );
    assert_eq!(done.locked, [Item::Track(2), J1, Item::Shape(0)]);
    assert_eq!(part(h.board(), "R1").place.at, Point::mm(111.0, 102.0));
    assert_eq!(part(h.board(), "J1"), part(&old, "J1"));
    assert_eq!(h.board().tracks[2], old.tracks[2]);
    // Of the old board nothing changed, and what did not move is still shared.
    assert_eq!(part(&old, "R1").place.at, Point::mm(110.0, 100.0));
    assert!(Arc::ptr_eq(&h.board().footprints[1], &old.footprints[1]));
}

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
fn turning_goes_about_a_point_or_each_item_itself() {
    let mut h = history();
    let turn = |about| Command::Rotate {
        items: vec![R1, Item::Via(0)],
        angle: 90.0,
        about,
    };
    step(&mut h, turn(Pivot::Point(Point::mm(100.0, 100.0))));
    let r1 = part(h.board(), "R1").place;
    assert_eq!((r1.at, r1.angle), (Point::mm(100.0, 90.0), 90.0));
    assert_eq!(h.board().vias[0].at, Point::mm(110.0, 79.0));
    step(&mut h, turn(Pivot::Each));
    let r1 = part(h.board(), "R1").place;
    assert_eq!((r1.at, r1.angle), (Point::mm(100.0, 90.0), 180.0));
}

#[test]
fn a_dimension_moves_as_a_whole() {
    let mut h = history();
    let line = (0..)
        .zip(&*h.board().shapes)
        .find(|(_, s)| h.board().texts.iter().any(|t| t.src == s.src));
    let item = Item::Shape(line.unwrap().0);
    let done = step(
        &mut h,
        Command::Move {
            items: vec![item],
            by: Point::mm(0.0, -5.0),
        },
    );
    assert!(done.change.changed.len() > 5, "{:?}", done.change);
    assert_eq!(h.board().texts[1].at, Point::mm(125.0, 69.85));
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
fn copies_are_free_and_know_what_they_are_copies_of() {
    let mut h = history();
    let done = step(
        &mut h,
        Command::Duplicate {
            items: vec![J1, Item::Zone(0)],
            by: Point::mm(5.0, 0.0),
        },
    );
    assert_eq!(done.change.added, [Item::Zone(1), Item::Footprint(2)]);
    let (b, copy) = (h.board(), &h.board().footprints[2]);
    assert!(!copy.locked && copy.uuid.is_empty());
    assert_eq!(copy.place.at, Point::mm(135.0, 100.0));
    assert_eq!(b.origin(copy.src), b.footprints[1].src);
    assert_ne!(copy.src, b.footprints[1].src);
}

#[test]
fn pasting_on_another_board_goes_by_names() {
    let from = load(&small()).board;
    let text = std::fs::read_to_string(small()).unwrap();
    let start = text.find("\t(footprint").unwrap();
    // A board without anything on it, one copper layer fewer and none of the nets.
    let empty = format!(
        "{}(net 1 \"OUT\")\n)\n",
        text[..start].replace("\t\t(6 \"In2.Cu\" signal)\n", "")
    );
    let path = std::env::temp_dir().join(format!("ecad-edit-{}.kicad_pcb", std::process::id()));
    std::fs::write(&path, empty).unwrap();
    let mut h = History::new(load(&path).board);
    std::fs::remove_file(&path).unwrap();

    let clipboard = Clipboard::copy(&from, &[R1, Item::Track(0), Item::Zone(0)]).unwrap();
    assert!(clipboard.area().contains(Point::mm(110.0, 100.0)));
    step(
        &mut h,
        Command::Paste {
            clipboard: Arc::new(clipboard),
            by: Point::ZERO,
        },
    );
    let b = h.board();
    let net = |id: NetId| &*b.nets[id.0 as usize].name;
    assert_eq!([net(b.tracks[0].net), net(b.zones[0].net)], ["OUT", "GND"]);
    let pads = &b.footprints[0].pads;
    assert_eq!([net(pads[0].net), net(pads[1].net)], ["GND", "OUT"]);
    assert_eq!(b.zones[0].layers.iter().collect::<Vec<_>>(), [b.layer("B.Cu").unwrap()]);
}

#[test]
fn locking_covers_every_kind() {
    let mut h = history();
    let items = all_items(h.board());
    for locked in [true, false, true] {
        let items = items.clone();
        step(&mut h, Command::Lock { items, locked });
        let whole = |i: &&Item| !matches!(i, Item::Property(..));
        let now = all_items(h.board());
        assert!(now.iter().filter(whole).all(|i| i.is_locked(h.board()) == locked));
    }
}

#[test]
fn lining_up_goes_by_edges_and_middles() {
    let items = vec![R1, Item::Via(0), Item::Via(1)];
    for to in [Edge::Left, Edge::Middle] {
        let place = |r: Rect| {
            if to == Edge::Left {
                r.min.x
            } else {
                (r.min.y + r.max.y) / 2
            }
        };
        let mut h = history();
        let items = items.clone();
        step(
            &mut h,
            Command::Align {
                items: items.clone(),
                to,
            },
        );
        let all: Vec<_> = items.iter().map(|&i| place(body(h.board(), i))).collect();
        assert!(all.iter().all(|p| (p - all[0]).abs() <= 1), "{to:?} {all:?}");
    }
    // What is locked stays, and the rest go to it.
    let mut h = history();
    let done = step(
        &mut h,
        Command::Align {
            items: vec![R1, J1],
            to: Edge::Right,
        },
    );
    assert_eq!(done.locked, [J1]);
    assert_eq!(body(h.board(), R1).max.x, body(h.board(), J1).max.x);
}

#[test]
fn spacing_makes_equal_gaps() {
    let mut h = history();
    let items = vec![R1, Item::Via(0), Item::Via(1), Item::Track(1)];
    let outer = |b: &Board| around(items.iter().map(|&i| body(b, i)));
    let before = outer(h.board());
    step(
        &mut h,
        Command::Space {
            items: items.clone(),
            along: Axis::X,
        },
    );
    let mut boxes: Vec<_> = items.iter().map(|&i| body(h.board(), i)).collect();
    boxes.sort_by_key(|r| r.min.x);
    let gaps: Vec<_> = boxes.windows(2).map(|w| w[1].min.x - w[0].max.x).collect();
    assert!(gaps.iter().all(|g| (g - gaps[0]).abs() <= 1), "{gaps:?}");
    let after = outer(h.board());
    assert_eq!((before.min.x, before.max.x), (after.min.x, after.max.x));
}

#[test]
fn settings_change_what_has_them() {
    let mut h = history();
    let mut set = |item, to| {
        step(&mut h, Command::Set { items: vec![item], to });
    };
    set(R1, Setting::Reference("R7".into()));
    set(R1, Setting::Value("22k".into()));
    set(R1, Setting::At(Point::mm(112.0, 95.0)));
    set(R1, Setting::Angle(30.0));
    set(R1, Setting::Side(Side::Bottom));
    set(Item::Track(0), Setting::Width(MM / 2));
    set(Item::Track(0), Setting::Layer(LayerId(2)));
    set(Item::Via(0), Setting::ViaSize(MM));
    set(Item::Via(0), Setting::ViaDrill(MM / 2));
    set(Item::Zone(0), Setting::Net(NetId(2)));
    let b = h.board();
    let r = part(b, "R7");
    assert_eq!(
        (r.value(), r.side, r.place.at),
        ("22k", Side::Bottom, Point::mm(112.0, 95.0))
    );
    assert_eq!(&*r.properties[0].text.as_ref().unwrap().text, "R7");
    assert_eq!((b.tracks[0].width, b.tracks[0].layer), (MM / 2, LayerId(2)));
    assert_eq!((b.vias[0].size, b.vias[0].drill), (MM, MM / 2));
    assert_eq!(b.zones[0].net, NetId(2));
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
    let mut h = history();
    let before = h.board().clone();
    let set = |item, to| Command::Set { items: vec![item], to };
    let refused = [
        set(Item::Via(0), Setting::ViaDrill(MM)),
        set(Item::Track(0), Setting::Width(0)),
        set(Item::Track(0), Setting::Layer(before.layer("F.SilkS").unwrap())),
        set(Item::Track(0), Setting::Layer(LayerId(99))),
        set(Item::Track(0), Setting::Net(NetId(99))),
        set(R1, Setting::Angle(f64::NAN)),
        set(R1, Setting::ViaSize(MM)),
        Command::Move {
            items: vec![Item::Track(99)],
            by: Point::ZERO,
        },
        Command::Move {
            items: vec![R1],
            by: Point::new(Nm::MAX, 0),
        },
        Command::Delete {
            items: vec![Item::Property(0, 0)],
        },
        Command::Align {
            items: vec![R1],
            to: Edge::Left,
        },
    ];
    for command in refused {
        assert!(h.apply(&command).is_err(), "{command:?}");
    }
    assert_same(h.board(), &before);
}

#[test]
fn new_items_are_checked_and_stand_at_the_end() {
    let mut h = history();
    let track = Track {
        shape: TrackShape::Line {
            start: Point::ZERO,
            end: Point::mm(1.0, 0.0),
        },
        width: MM / 4,
        layer: LayerId(0),
        net: NetId(1),
        locked: false,
        src: None,
    };
    let corner = ShapeKind::Line {
        start: Point::ZERO,
        end: Point::mm(0.0, 9.0),
    };
    let outline = New::outline(h.board(), corner).unwrap();
    let done = step(&mut h, Command::Add(vec![New::Track(track), outline]));
    assert_eq!(
        done.change.added,
        [Item::Track(3), Item::Shape(h.board().shapes.len() as u32 - 1)]
    );
    assert_eq!(
        h.board().shapes.last().unwrap().layer,
        h.board().layer("Edge.Cuts").unwrap()
    );
    assert_ne!(h.board().tracks[3].src, None);
    let wrong = Track { width: 0, ..track };
    assert!(h.apply(&Command::Add(vec![New::Track(wrong)])).is_err());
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
