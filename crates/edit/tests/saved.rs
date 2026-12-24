//! An edited board, saved and read again. KiCad's own program is asked in `kicad.rs`.

mod common;

use common::compare::*;
use common::dice::Dice;
use common::*;
use ecad_edit::*;
use ecad_kicad::{LoadedBoard, Tree, load_board, write_board};
use ecad_model::*;

/// The board that is read from what was written.
fn again(tree: &Tree, from: &std::path::Path) -> Board {
    let folder = Folder::new("again");
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, tree.to_bytes()).unwrap();
    let project = from.with_extension("kicad_pro");
    if project.exists() {
        std::fs::copy(project, path.with_extension("kicad_pro")).unwrap();
    }
    load_board(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", from.display()))
        .board
}

fn written(loaded: &LoadedBoard, board: &Board) -> String {
    String::from_utf8(write_board(loaded, board).unwrap().to_bytes().into_owned()).unwrap()
}

fn edited(loaded: &LoadedBoard, commands: &[Command]) -> Board {
    let mut h = History::new(loaded.board.clone());
    for c in commands {
        h.apply(c).unwrap_or_else(|e| panic!("{c:?}: {e}"));
    }
    h.board().clone()
}

/// Lines that are only in one of two texts, which are otherwise in the same order.
fn differences<'a>(a: &'a str, b: &'a str) -> (Vec<&'a str>, Vec<&'a str>) {
    let (a, b): (Vec<_>, Vec<_>) = (a.lines().collect(), b.lines().collect());
    let same = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let (a, b) = (&a[same..], &b[same..]);
    let tail = a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| a == b).count();
    (a[..a.len() - tail].to_vec(), b[..b.len() - tail].to_vec())
}

#[test]
fn a_moved_part_changes_one_line() {
    let loaded = load(&small());
    let old = written(&loaded, &loaded.board);
    assert_eq!(old, std::fs::read_to_string(small()).unwrap());
    let by = Point::mm(1.5, -2.0);
    let board = edited(&loaded, &[Command::Move { items: vec![R1], by }]);
    let new = written(&loaded, &board);
    assert_eq!(
        differences(&old, &new),
        (vec!["\t\t(at 110 100)"], vec!["\t\t(at 111.5 98)"])
    );
}

#[test]
fn a_part_turned_over_keeps_what_is_not_understood() {
    let loaded = load(&small());
    let board = edited(
        &loaded,
        &[Command::TurnOver {
            items: vec![R1],
            about: Pivot::Each,
        }],
    );
    let new = written(&loaded, &board);
    assert!(new.contains("(future_word \"KiCad 11 may know this\" 1.50)"));
    let start = new.find("(footprint").unwrap();
    let part = &new[start..new[start + 1..].find("(footprint").unwrap() + start];
    for line in [
        "(layer \"B.Cu\")",
        "(at 110 100 180)",
        "(layers \"B.Cu\" \"B.Mask\" \"B.Paste\")",
        "(justify mirror)",
        "(at -0.825 0 180)",
        "(start -0.8 -0.4)",
    ] {
        assert!(part.contains(line), "{line}\n{part}");
    }
    assert!(!part.contains("\"F."), "{part}");
    assert_same_but_names(&again(&write_board(&loaded, &board).unwrap(), &small()), &board);
}

#[test]
fn deleting_a_part_takes_it_out_of_its_group() {
    let loaded = load(&small());
    let delete = |items| Command::Delete { items };
    let new = written(&loaded, &edited(&loaded, &[delete(vec![R1])]));
    assert!(!new.contains("10000000-0000-4000-8000-000000000001") && new.contains("(group \"Input\""));
    let new = written(&loaded, &edited(&loaded, &[delete(vec![R1, Item::Track(0)])]));
    assert!(!new.contains("(group"));
}

/// KiCad does not open a file that has these the other way around.
#[test]
fn old_files_have_a_word_for_locked_but_a_list_in_properties() {
    let folder = Folder::new("old");
    let path = folder.0.join("a.kicad_pcb");
    let text = std::fs::read_to_string(small()).unwrap();
    std::fs::write(&path, text.replace("(version 20260206)", "(version 20230620)")).unwrap();
    let loaded = load(&path);
    let items = vec![Item::Track(0), Item::Property(0, 0)];
    let new = written(&loaded, &edited(&loaded, &[Command::Lock { items, locked: true }]));
    let count = |text: &str, what: &str| text.matches(what).count();
    assert_eq!(count(&new, "(locked yes)"), count(&text, "(locked yes)") + 1);
    assert_eq!(count(&new, "(segment locked"), 1);
}

/// KiCad does not open a file with a dimension that starts with anything but its type.
#[test]
fn a_locked_dimension_still_starts_with_its_type() {
    let loaded = load(&small());
    let items = all_items(&loaded.board);
    let new = written(&loaded, &edited(&loaded, &[Command::Lock { items, locked: true }]));
    let start = new.split_once("(dimension").unwrap().1;
    let words: Vec<_> = start.split_whitespace().take(4).collect();
    assert_eq!(words, ["(type", "aligned)", "(locked", "yes)"]);
}

#[test]
fn a_copy_has_everything_but_the_names() {
    let loaded = load(&small());
    let copy = Command::Duplicate {
        items: vec![R1],
        by: Point::mm(0.0, 5.0),
    };
    let new = written(&loaded, &edited(&loaded, std::slice::from_ref(&copy)));
    assert_eq!(new.matches("(future_word").count(), 2);
    let mut names: Vec<_> = new.split("(uuid \"").skip(1).map(|r| &r[..36]).collect();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    // The dimension of the small board shares its name with its text, as KiCad writes it.
    assert_eq!(names.len(), count - 1);
    assert_eq!(new, written(&loaded, &edited(&loaded, &[copy])));
}

#[test]
fn new_items_are_written_as_kicad_does() {
    let loaded = load(&small());
    let b = &loaded.board;
    let track = Track {
        shape: TrackShape::Line {
            start: Point::mm(1.0, 2.0),
            end: Point::mm(3.0, 2.5),
        },
        width: MM / 4,
        layer: LayerId(1),
        net: b.net("GND").unwrap(),
        locked: true,
        src: None,
    };
    let edge = ShapeKind::Circle {
        centre: Point::mm(9.0, 9.0),
        radius: MM,
    };
    let text = Text {
        text: "a \"b\"".into(),
        at: Point::mm(5.0, 5.0),
        angle: 90.0,
        src: None,
        ..b.texts[0].clone()
    };
    // The same things without their number are written anew, and not as copies.
    let mut part = (*b.footprints[0]).clone();
    part.uuid = "".into();
    let add = Command::Add(vec![
        New::Track(track),
        New::outline(b, edge).unwrap(),
        New::Text(text),
        New::Via(b.vias[1]),
        New::Zone(b.zones[0].clone()),
        New::Footprint(part.into()),
    ]);
    let board = edited(&loaded, &[add]);
    let new = written(&loaded, &board);
    let lines = "\t(segment\n\t\t(start 1 2)\n\t\t(end 3 2.5)\n\t\t(width 0.25)\n\t\t(locked yes)\n\t\t(layer \"In1.Cu\")\n\t\t(net \"GND\")\n\t\t(uuid \"";
    assert!(new.contains(lines), "{new}");
    assert_same_but_names(&again(&write_board(&loaded, &board).unwrap(), &small()), &board);
}

#[test]
fn any_row_of_changes_is_read_back_as_it_was() {
    let loaded = load(&small());
    for n in 0..200 {
        check(&loaded, &small(), n, 12);
    }
}

/// Makes changes, saves the board and reads it again, then takes the changes back and saves again.
fn check(loaded: &LoadedBoard, path: &std::path::Path, seed: u64, count: usize) {
    let mut dice = Dice(seed);
    let mut h = History::new(loaded.board.clone());
    let mut done = Vec::new();
    for _ in 0..count {
        let command = dice.command(h.board());
        if h.apply(&command).is_ok_and(|o| !o.change.is_empty()) {
            done.push(command);
        }
    }
    let told = |e: &dyn std::fmt::Display| panic!("{} {seed}: {e}\n{done:?}", path.display());
    let tree = write_board(loaded, h.board()).unwrap_or_else(|e| told(&e));
    let new = again(&tree, path);
    if let Some(at) = difference_but_names(&new, h.board()).filter(|at| !is_known(&loaded.tree, &done, at)) {
        told(&at);
    }
    while h.undo().is_some() {}
    let back = write_board(loaded, h.board()).unwrap();
    assert!(back.to_bytes() == loaded.tree.to_bytes(), "{}", path.display());
}

/// Needs the corpus. Moves, turns over, renames and locks one part of every board.
#[test]
#[ignore]
fn an_edit_of_one_part_changes_only_its_lines() {
    for path in boards() {
        let loaded = load(&path);
        let Some(n) = loaded
            .board
            .footprints
            .iter()
            .rposition(|f| !f.locked && f.property("Value").is_some())
        else {
            continue;
        };
        let items = vec![Item::Footprint(n as u32)];
        let node = loaded
            .tree
            .node(loaded.board.footprints[n].src.unwrap())
            .unwrap()
            .span();
        // KiCad reads a file with stray brackets no further than this either.
        let Ok(old) = String::from_utf8(loaded.tree.to_bytes().into_owned()) else {
            continue;
        };
        let commands = [
            Command::Move {
                items: items.clone(),
                by: Point::mm(1.0, 1.0),
            },
            Command::TurnOver {
                items: items.clone(),
                about: Pivot::Each,
            },
            Command::Set {
                items: items.clone(),
                to: Setting::Value("new".into()),
            },
            Command::Lock { items, locked: true },
        ];
        for command in commands {
            let new = written(&loaded, &edited(&loaded, std::slice::from_ref(&command)));
            let after = old.len() - node.end;
            assert!(new != old, "{} {command:?}", path.display());
            assert!(new[..node.start] == old[..node.start], "{} {command:?}", path.display());
            assert!(
                new[new.len() - after..] == old[node.end..],
                "{} {command:?}",
                path.display()
            );
            let (gone, come) = differences(&old, &new);
            if matches!(command, Command::Move { .. }) && gone.len() != 1 {
                // More than its place only when it has something that says where it is on the board.
                let part = &old[node.clone()];
                let absolute = ["(zone", "render_cache", "(dimension", "(image", "(barcode", "(point"];
                assert!(
                    absolute.iter().any(|a| part.contains(a)),
                    "{} {gone:?} {come:?}",
                    path.display()
                );
            }
        }
    }
}

/// Where the board shows something else than its file, which KiCad has no way to say or draws differently.
fn is_known(tree: &Tree, done: &[Command], difference: &str) -> bool {
    let has = |wanted: &dyn Fn(ecad_kicad::Node) -> bool| tree.root().args().any(wanted);
    let odd = |c: &Command| matches!(c, Command::Rotate { angle, .. } if angle % 90.0 != 0.0);
    // A target always stands upright, and a dimension along x or y always runs along one of them.
    let upright = |n: ecad_kicad::Node| n.head() == b"target" || n.get("type").is_some_and(|t| t.has("orthogonal"));
    // On a layer without a side the text of a box starts at its other edge once it is turned over.
    let over = |c: &Command| matches!(c, Command::TurnOver { .. });
    let boxed = |n: ecad_kicad::Node| matches!(n.head(), b"gr_text_box" | b"table");
    difference.starts_with("shapes") && done.iter().any(odd) && has(&upright)
        || difference.starts_with("texts") && done.iter().any(over) && has(&boxed)
}

/// Needs the corpus: `cargo test --release -- --ignored`.
#[test]
#[ignore]
fn any_row_of_changes_to_a_real_board_is_read_back_as_it_was() {
    let mut failed = 0;
    for path in boards() {
        let loaded = load(&path);
        for seed in 0..4 {
            let run = || check(&loaded, &path, seed, 15);
            failed += std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).is_err() as usize;
        }
    }
    assert_eq!(failed, 0);
}
