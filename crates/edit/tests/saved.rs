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
fn a_part_that_names_its_layer_twice_is_turned_over_by_the_last() {
    let folder = Folder::new("two-layers");
    let path = folder.0.join("a.kicad_pcb");
    let text = std::fs::read_to_string(small()).unwrap();
    let uuid = "(uuid \"10000000-0000-4000-8000-000000000001\")";
    std::fs::write(&path, text.replacen(uuid, &format!("{uuid}\n\t\t(layer \"F.Cu\")"), 1)).unwrap();
    let loaded = load(&path);
    let over = Command::TurnOver {
        items: vec![R1],
        about: Pivot::Each,
    };
    let board = edited(&loaded, &[over]);
    let read = again(&write_board(&loaded, &board).unwrap(), &path);
    assert_eq!(part(&read, "R1").side, Side::Bottom);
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
        New::Via(b.vias[1].clone()),
        New::Zone(b.zones[0].clone()),
        New::Footprint(part.into()),
    ]);
    let board = edited(&loaded, &[add]);
    let new = written(&loaded, &board);
    let lines = "\t(segment\n\t\t(start 1 2)\n\t\t(end 3 2.5)\n\t\t(width 0.25)\n\t\t(locked yes)\n\t\t(layer \"In1.Cu\")\n\t\t(net \"GND\")\n\t\t(uuid \"";
    assert!(new.contains(lines), "{new}");
    assert_same_but_names(&again(&write_board(&loaded, &board).unwrap(), &small()), &board);
}

/// Every setting of an area, changed where it stands, in a copy and in one that is new to the file.
#[test]
fn the_settings_of_an_area_are_read_back() {
    let loaded = load(&small());
    let offsets = [(LayerId(0), Point::mm(0.25, -0.5))].into_iter().collect();
    let hatch = Hatch {
        width: MM / 2,
        gap: MM,
        angle: 30.0,
        smoothing: Smoothing::FineFillet,
        smoothed: 0.2,
        smallest_hole: 0.15,
        offsets,
    };
    let pours = [
        (PourStyle::Solid, Corners::Chamfer(MM), Islands::Keep),
        (
            PourStyle::Hatched(hatch),
            Corners::Fillet(MM / 3),
            Islands::RemoveBelow(2.5e12),
        ),
        (PourStyle::Solid, Corners::Sharp, Islands::Remove),
    ];
    for (n, (style, corners, islands)) in pours.into_iter().enumerate() {
        let mut zone = (*loaded.board.zones[0]).clone();
        zone.pour = Pour {
            style,
            corners,
            islands,
        };
        zone.name = (n > 0).then(|| "Heat".into());
        (zone.priority, zone.clearance, zone.min_width) = (n as u32, MM / 7, MM / 3);
        (zone.join, zone.spoke_gap, zone.spoke_width) = (PadJoin::SpokesOnHoles, MM / 4, MM / 5);
        let add = Command::Add(vec![New::Zone(zone.clone().into())]);
        let added = edited(&loaded, &[add]);
        assert_same_but_names(&again(&write_board(&loaded, &added).unwrap(), &small()), &added);
        // In a file, a grid is only moved as KiCad wrote it.
        if n != 1 {
            let mut board = loaded.board.clone();
            std::sync::Arc::make_mut(&mut board.zones)[0] = zone.into();
            assert_same_but_names(&again(&write_board(&loaded, &board).unwrap(), &small()), &board);
        }
    }
}

#[test]
fn the_pieces_of_an_area_stay_in_their_order() {
    let loaded = load(&small());
    let mut board = loaded.board.clone();
    let zone = std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut board.zones)[0]);
    let piece = |n: i64| ZoneFill {
        layer: LayerId(0),
        outline: [(0, 0), (1, 0), (0, 1)]
            .map(|(x, y)| Point::new(n * MM + x, y))
            .to_vec(),
        island: n == 2,
    };
    zone.fills = (1..4).map(piece).collect();
    let saved = again(&write_board(&loaded, &board).unwrap(), &small());
    assert_eq!(saved.zones[0].fills, board.zones[0].fills);
}

#[test]
fn a_copied_area_has_a_name_of_its_own_that_the_file_keeps() {
    let loaded = load(&small());
    let copy = |by| Command::Duplicate {
        items: vec![Item::Zone(0)],
        by: Point::mm(by, 0.0),
    };
    let board = edited(&loaded, &[copy(30.0), copy(60.0)]);
    let names = |b: &Board| b.zones.iter().map(|z| z.uuid).collect::<Vec<_>>();
    let mut made = names(&board);
    assert_eq!(names(&again(&write_board(&loaded, &board).unwrap(), &small())), made);
    made.sort_unstable();
    made.dedup();
    assert!(made.len() == board.zones.len() && made[0] != 0);
}

#[test]
fn a_copy_of_an_area_without_a_name_keeps_its_own() {
    let folder = Folder::new("nameless-area");
    let path = folder.0.join("a.kicad_pcb");
    let text = std::fs::read_to_string(small()).unwrap();
    let zone = text.find("(zone").unwrap();
    let name = zone + text[zone..].find("(uuid").unwrap();
    let end = name + text[name..].find(')').unwrap() + 1;
    std::fs::write(&path, [&text[..name], &text[end..]].concat()).unwrap();
    let loaded = load(&path);
    assert_eq!(loaded.board.zones[0].uuid, 0);
    let copy = Command::Duplicate {
        items: vec![Item::Zone(0)],
        by: Point::mm(30.0, 0.0),
    };
    let board = edited(&loaded, &[copy]);
    let saved = again(&write_board(&loaded, &board).unwrap(), &path);
    let names = |b: &Board| b.zones.iter().map(|z| z.uuid).collect::<Vec<_>>();
    assert_eq!(names(&saved), names(&board));
}

#[test]
fn what_few_boards_have_is_written_anew_as_well() {
    let loaded = load(&rare());
    let b = &loaded.board;
    let vias = b.vias.iter().map(|via| New::Via(via.clone()));
    let parts = b.footprints.iter().map(|part| {
        let mut part = (**part).clone();
        part.uuid = "".into();
        New::Footprint(part.into())
    });
    let board = edited(&loaded, &[Command::Add(vias.chain(parts).collect())]);
    assert_same_but_names(&again(&write_board(&loaded, &board).unwrap(), &rare()), &board);
}

#[test]
fn a_flat_dimension_that_is_turned_measures_the_other_way() {
    let folder = Folder::new("dimension");
    let path = folder.0.join("a.kicad_pcb");
    let text = std::fs::read_to_string(small()).unwrap();
    let text = text.replace("(type aligned)", "(type orthogonal)");
    std::fs::write(&path, text.replace("(height -4)", "(height 0)\n(orientation 0)")).unwrap();
    let loaded = load(&path);
    let is_drawn = |s: &Shape| loaded.tree.node(s.src.unwrap()).unwrap().head() == b"dimension";
    let line = loaded.board.shapes.iter().position(is_drawn).unwrap();
    let turn = Command::Rotate {
        items: vec![Item::Shape(line as u32)],
        angle: 90.0,
        about: Pivot::Point(Point::ZERO),
    };
    let board = edited(&loaded, &[turn]);
    assert!(written(&loaded, &board).contains("(orientation 1)"));
    assert_same_but_names(&again(&write_board(&loaded, &board).unwrap(), &path), &board);
}

#[test]
fn a_net_that_nothing_is_on_stays_out_of_the_file() {
    let old = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad/tests/files/old.kicad_pcb");
    let loaded = load(&old);
    let mut board = loaded.board.clone();
    let first = board.nets.len() as u32;
    for name in ["ONLY_DRAWN", "USED"] {
        let name = name.into();
        std::sync::Arc::make_mut(&mut board.nets).push(Net { name, class: 0 });
    }
    assert!(write_board(&loaded, &board).unwrap().to_bytes() == loaded.tree.to_bytes());

    std::sync::Arc::make_mut(&mut board.tracks)[0].net = NetId(first + 1);
    let new = written(&loaded, &board);
    assert!(new.contains("USED") && !new.contains("ONLY_DRAWN"), "{new}");
    let again = again(&write_board(&loaded, &board).unwrap(), &old);
    assert_eq!(&*again.nets[again.tracks[0].net.0 as usize].name, "USED");
}

#[test]
fn any_row_of_changes_is_read_back_as_it_was() {
    for path in [small(), rare()] {
        let loaded = load(&path);
        for n in 0..200 {
            check(&loaded, &path, n, 12);
        }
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
        // Locking all that is in a group locks the group, which is elsewhere in the file.
        let is_grouped = |f: &Footprint| loaded.board.groups.iter().any(|g| g.members.contains(&f.src.unwrap()));
        let Some(n) = loaded
            .board
            .footprints
            .iter()
            .rposition(|f| !f.locked && f.property("Value").is_some() && !is_grouped(f))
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
    // There the text of a dimension also reaches the other way from its place, so its lines stop elsewhere.
    let measure = |n: ecad_kicad::Node| n.head() == b"dimension";
    // Only of upright boxes KiCad counts the line round it, so at an angle the text goes in by half that line.
    // KiCad has no way to say that a target is locked.
    let lock = |c: &Command| matches!(c, Command::Lock { .. });
    let target = |n: ecad_kicad::Node| n.head() == b"target";
    // A field on a private layer cannot be seen, so nobody can turn it over by itself. It would show then.
    let field = |i: &Item| matches!(i, Item::Property(..));
    let bares = |c: &Command| matches!(c, Command::TurnOver { items, .. } if items.iter().any(field));
    let private = |n: ecad_kicad::Node| n.get("private_layers").is_some();
    // A whole circle in an outline has no direction in the file, so once turned over it is read the other way round.
    let circle = |a: ecad_kicad::Node| {
        let at = |word| {
            a.get(word)
                .map(|p| p.args().map(|n| n.raw().to_vec()).collect::<Vec<_>>())
        };
        a.head() == b"arc" && at("start") == at("end")
    };
    let round = |n: ecad_kicad::Node| {
        let mut rings = n.all("polygon").filter_map(|p| p.get("pts"));
        n.head() == b"zone" && rings.any(|r| r.args().any(circle))
    };
    difference.starts_with("shapes") && done.iter().any(lock) && has(&target)
        || difference.starts_with("zones") && done.iter().any(over) && has(&round)
        || difference.starts_with("shapes") && done.iter().any(odd) && has(&upright)
        || difference.starts_with("shapes") && done.iter().any(over) && has(&measure)
        || difference.starts_with("texts") && done.iter().any(|c| over(c) || odd(c)) && has(&boxed)
        || difference.starts_with("footprints") && done.iter().any(bares) && has(&private)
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

#[test]
fn a_part_gets_a_3d_model_and_nothing_else_changes() {
    let loaded = load(&small());
    let old = written(&loaded, &loaded.board);
    let model = Model3d {
        path: "${KIPRJMOD}/Project_parts.3dshapes/R.step".into(),
        visible: true,
        opacity: 1.0,
        offset: [0.0; 3],
        scale: [1.0; 3],
        rotate: [0.0; 3],
    };
    let to = Setting::Models("Project_parts:R".into(), vec![model.clone()]);
    let set = Command::Set { items: vec![R1], to };
    let board = edited(&loaded, &[set]);
    let new = written(&loaded, &board);
    let folder = Folder::new("models");
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, &new).unwrap();
    let Item::Footprint(n) = R1 else { panic!() };
    let part = load_board(&path).unwrap().board.footprints[n as usize].clone();
    assert_eq!((&*part.library, &part.models), ("Project_parts:R", &vec![model]));
    let before = &loaded.board.footprints[n as usize];
    assert_eq!((&part.pads, &part.shapes), (&before.pads, &before.shapes));
    let kept = |text: &str| text.lines().filter(|line| line.contains("future_word")).count();
    assert_eq!(kept(&new), kept(&old));
}
