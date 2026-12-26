//! Updates from the schematic: many changes in one step, and parts that come from a library.

mod common;

use std::path::Path;
use std::sync::Arc;

use common::compare::assert_same_but_names;
use common::*;
use ecad_edit::*;
use ecad_kicad::{FootprintFiles, KicadFolders, LoadedBoard};
use ecad_model::*;

const DIODE: &str = "Own:D_Test";

/// The diode of the tests as a library of the project has it. `change` may write it as another version would.
fn diode(board: &Board, change: impl Fn(&str) -> String) -> (Arc<str>, Arc<LibraryFootprint>) {
    let folder = Folder::new("library");
    let library = folder.0.join("own.pretty");
    std::fs::create_dir_all(&library).unwrap();
    let text = include_str!("files/diode.kicad_mod");
    std::fs::write(library.join("D_Test.kicad_mod"), change(text)).unwrap();
    let table = r#"(fp_lib_table (lib (name "Own")(type "KiCad")(uri "${KIPRJMOD}/own.pretty")))"#;
    std::fs::write(folder.0.join("fp-lib-table"), table).unwrap();
    let none = folder.0.join("none");
    let folders = KicadFolders {
        settings: none.clone(),
        shared: none,
    };
    let name: Arc<str> = DIODE.into();
    let mut files = FootprintFiles::default();
    let found = files.find(&folder.0.join("a.kicad_pcb"), &board.layers, [&name], &folders, &|| {
        false
    });
    let found = found.unwrap().by_name[&name].as_ref().unwrap().clone();
    (name, found)
}

fn fields(all: &[(&str, &str)]) -> Vec<(Arc<str>, Arc<str>)> {
    all.iter()
        .map(|(name, value)| ((*name).into(), (*value).into()))
        .collect()
}

fn pad(board: &Board, pad: usize, net: &str, pin_type: &str) -> PadUpdate {
    PadUpdate {
        pad,
        net: board.net(net).unwrap(),
        function: Some(format!("P{pad}").into()),
        pin_type: pin_type.into(),
    }
}

fn update(to: Update) -> Command {
    Command::Update(Arc::new(to))
}

fn saved_and_read(loaded: &LoadedBoard, board: &Board) -> (String, LoadedBoard) {
    let text = written(loaded, board);
    let folder = Folder::new("saved");
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, &text).unwrap();
    (text, load(&path))
}

/// The piece of a file that starts with `start`, up to the end of its list.
fn list<'a>(text: &'a str, start: &str) -> &'a str {
    let from = text.find(start).unwrap_or_else(|| panic!("no {start} in\n{text}"));
    let mut depth = 0;
    let end = text[from..].find(|c| {
        depth += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        depth == 0
    });
    &text[from..=from + end.unwrap()]
}

#[test]
fn a_new_part_is_written_from_its_library_and_not_from_the_model() {
    let loaded = load(&small());
    let mut h = History::new(loaded.board.clone());
    let new = PartUpdate {
        footprint: Some(diode(h.board(), str::to_owned)),
        link: Some("/sheet/symbol".into()),
        fields: fields(&[
            ("Reference", "D7"),
            ("Value", "1N4148"),
            ("Sheetname", "/Power/"),
            ("Sheetfile", "power.kicad_sch"),
            ("Maker", "Acme"),
        ]),
        do_not_fit: Some(true),
        not_in_bom: Some(false),
        not_in_positions: Some(true),
        pads: vec![pad(h.board(), 0, "GND", "passive"), pad(h.board(), 1, "OUT", "")],
    };
    let at = Point::new(200 * MM, 50 * MM);
    let done = step(
        &mut h,
        update(Update {
            add: vec![(at, new)],
            ..Default::default()
        }),
    );
    assert_eq!(done.change.added, [Item::Footprint(2)]);
    let (text, read) = saved_and_read(&loaded, h.board());
    assert_same_but_names(&read.board, h.board());
    let d7 = part(&read.board, "D7");
    assert_eq!(
        (d7.place.at, d7.side, d7.path.as_deref()),
        (at, Side::Top, Some("/sheet/symbol"))
    );
    assert_eq!(
        (d7.property("Maker"), d7.property("Sheetname")),
        (Some("Acme"), Some("/Power/"))
    );

    // What the model has no place for is there as well, and what only a library has is not.
    let own = list(&text, "(footprint \"Own:D_Test\"");
    for kept in [
        "(solder_mask_margin 0.07)",
        "(tags \"diode test\")",
        "(attr smd allow_missing_courtyard exclude_from_pos_files dnp)",
        "(zone_connect 2)",
        "(thermal_bridge_angle 45)",
        "(property pad_prop_heatsink)",
        "(pinfunction \"P0\")",
        "(pintype \"passive\")",
        "(sheetfile \"power.kicad_sch\")",
        "(unlocked yes)",
        "\"${REFERENCE}\"",
        "(xy 199.5 49.5) (xy 200.5 49.5) (xy 200.5 50.5)",
    ] {
        assert!(own.contains(kept) || spaced(own).contains(kept), "{kept}\n{own}");
    }
    for gone in ["(version", "(generator", "REF**", "a0000000-"] {
        assert!(!own.contains(gone), "{gone}\n{own}");
    }
    // Nothing else in the file changed.
    let before = std::fs::read_to_string(small()).unwrap();
    assert_eq!(text.replace(&format!("\n\t{own}"), ""), before);
}

fn spaced(text: &str) -> String {
    on_one_line(text)
}

#[test]
fn another_footprint_keeps_the_place_and_the_fields() {
    let loaded = load(&small());
    let mut h = History::new(loaded.board.clone());
    // On the other side, at an odd angle, with its reference moved away and hidden from the usual place.
    let moves = [
        Command::TurnOver {
            items: vec![R1],
            about: Pivot::Each,
        },
        Command::Rotate {
            items: vec![R1],
            angle: 30.0,
            about: Pivot::Each,
        },
        Command::Move {
            items: vec![Item::Property(0, 0)],
            by: Point::new(3 * MM, MM),
        },
    ];
    for command in moves {
        h.apply(&command).unwrap();
    }
    let before = part(h.board(), "R1").clone();
    let new = PartUpdate {
        footprint: Some(diode(h.board(), str::to_owned)),
        fields: fields(&[("Value", "BAT54")]),
        pads: vec![pad(h.board(), 0, "OUT", "input")],
        ..Default::default()
    };
    let done = step(
        &mut h,
        update(Update {
            parts: vec![(0, new)],
            ..Default::default()
        }),
    );
    assert_eq!(done.change.changed, [R1]);
    let after = part(h.board(), "R1");
    assert_eq!(
        (after.place, after.side, &after.uuid),
        (before.place, before.side, &before.uuid)
    );
    assert_eq!(after.properties[0], before.properties[0]);
    let texts = [&before, after].map(|f| f.properties[1].text.clone().unwrap());
    assert_eq!(
        (texts[0].at, texts[0].angle, &*texts[1].text),
        (texts[1].at, texts[1].angle, "BAT54")
    );
    assert_eq!((after.pads.len(), &*after.library), (3, DIODE));

    let (text, read) = saved_and_read(&loaded, h.board());
    assert_same_but_names(&read.board, h.board());
    let own = list(&text, "(footprint \"Own:D_Test\"");
    assert!(
        own.contains("10000000-0000-4000-8000-000000000001"),
        "its own name\n{own}"
    );
    assert!(
        own.contains("10000000-0000-4000-8000-000000000002"),
        "that of its reference\n{own}"
    );
    assert!(own.contains("(zone_connect 2)") && !own.contains("a0000000-"), "{own}");
    // It stays where it was in the file, and in its group.
    assert!(text.find(DIODE) < text.find("Connector:Pin_1x01"));
    assert!(text.contains("(members \"10000000-0000-4000-8000-000000000001\""));
}

/// A library's part with pads that differ per layer, holes drilled out again and drawings only the library shows.
#[test]
fn what_is_rare_in_a_library_comes_along_on_both_sides() {
    let board = std::fs::read_to_string(rare()).unwrap();
    let part = list(&board, "(footprint \"Test:Differs_per_layer\"");
    let part = part.replace("(net \"GND\")", "").replace("(net \"OUT\")", "");
    let loaded = load(&small());
    for over in [false, true] {
        let mut h = History::new(loaded.board.clone());
        if over {
            let (items, about) = (vec![R1], Pivot::Each);
            h.apply(&Command::TurnOver { items, about }).unwrap();
        }
        let new = PartUpdate {
            footprint: Some(diode(h.board(), |_| {
                part.replacen("(layer", "(version 20260206) (layer", 1)
            })),
            pads: vec![pad(h.board(), 0, "OUT", "input"), pad(h.board(), 1, "GND", "")],
            ..Default::default()
        };
        let all = Update {
            parts: vec![(0, new.clone())],
            add: vec![(Point::mm(50.0, 50.0), new)],
            ..Default::default()
        };
        step(&mut h, update(all));
        for made in [0, 2].map(|n: usize| &h.board().footprints[n]) {
            assert_eq!((made.private.shapes.len(), made.private.texts.len()), (1, 1));
            assert!(made.pads.iter().all(|p| !p.others.is_empty()) && made.same_numbers_join);
            assert_eq!((&*made.pads[0].pin_type, &*made.pads[1].pin_type), ("input", ""));
        }
        let (text, read) = saved_and_read(&loaded, h.board());
        assert_same_but_names(&read.board, h.board());
        assert_eq!(text.matches("(pinfunction \"P0\")").count(), 2);
        assert!(
            on_one_line(&text).contains("(pinfunction \"P0\") (pintype \"input\")"),
            "{text}"
        );
    }
}

#[test]
fn a_copy_of_a_changed_part_is_written_like_it() {
    let loaded = load(&small());
    let mut h = History::new(loaded.board.clone());
    let new = PartUpdate {
        footprint: Some(diode(h.board(), str::to_owned)),
        ..Default::default()
    };
    let all = Update {
        parts: vec![(0, new.clone())],
        add: vec![(Point::ZERO, new)],
        ..Default::default()
    };
    h.apply(&update(all)).unwrap();
    let copies = Command::Duplicate {
        items: vec![R1, Item::Footprint(2)],
        by: Point::new(10 * MM, 0),
    };
    step(&mut h, copies);
    let (text, read) = saved_and_read(&loaded, h.board());
    assert_same_but_names(&read.board, h.board());
    assert_eq!(text.matches("(zone_connect 2)").count(), 4);
    let mut names: Vec<_> = text.lines().filter(|l| l.contains("(uuid ")).collect();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count, "every item has a name of its own");
}

#[test]
fn everything_at_once_is_one_step() {
    let loaded = load(&small());
    let mut h = History::new(loaded.board.clone());
    let changed = PartUpdate {
        fields: fields(&[("Reference", "J9"), ("Maker", "Acme")]),
        link: Some("/new".into()),
        not_in_bom: Some(true),
        pads: vec![PadUpdate {
            pad: 0,
            net: NetId(h.board().nets.len() as u32),
            function: Some("Pin".into()),
            pin_type: "passive".into(),
        }],
        ..Default::default()
    };
    let class = NetClass {
        name: "Fast".into(),
        ..Default::default()
    };
    let all = Update {
        nets: vec![("NEW".into(), class)],
        renamed: vec![],
        copper: vec![(Item::Track(0), NetId(h.board().nets.len() as u32))],
        parts: vec![(1, changed)],
        remove: vec![0],
        add: vec![(
            Point::ZERO,
            PartUpdate {
                footprint: Some(diode(h.board(), str::to_owned)),
                ..Default::default()
            },
        )],
    };
    let done = step(&mut h, update(all));
    // What was changed counts as gone and new, as a part before it is gone.
    assert_eq!(done.change.changed, []);
    assert_eq!(done.change.removed, [Item::Track(0), R1, J1]);
    assert_eq!(
        done.change.added,
        [Item::Track(0), Item::Footprint(0), Item::Footprint(1)]
    );
    let j9 = part(h.board(), "J9");
    let net = &h.board().nets[j9.pads[0].net.0 as usize];
    assert_eq!(
        (&*net.name, &*h.board().classes[net.class as usize].name),
        ("NEW", "Fast")
    );
    let (text, read) = saved_and_read(&loaded, h.board());
    assert_same_but_names(&read.board, h.board());
    assert!(text.contains("(attr through_hole exclude_from_bom)") && text.contains("(path \"/new\")"));
    assert!(on_one_line(&text).contains("(pinfunction \"Pin\") (pintype \"passive\")"));
    h.undo().unwrap();
    assert_eq!(written(&loaded, h.board()), std::fs::read_to_string(small()).unwrap());
}

/// The small board as KiCad 7 would have it, as far as it matters here.
fn old_board() -> LoadedBoard {
    let text = std::fs::read_to_string(small()).unwrap();
    let text = text.replace("(version 20260206)", "(version 20221018)");
    let text = text.replace("(property \"Reference\"", "(fp_text reference");
    let text = text.replace("(property \"Value\"", "(fp_text value");
    let folder = Folder::new("old");
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, text).unwrap();
    load(&path)
}

#[test]
fn libraries_and_boards_of_other_versions_mean_the_same() {
    let seven = |text: &str| {
        let text = text.replace("20260206", "20221018");
        let text = text.replace("(property \"Reference\"", "(fp_text reference");
        text.replace("(property \"Value\"", "(fp_text value")
            .replace(list(&text, "(property \"Datasheet\""), "(property \"Old\" \"x\")")
            .replace("(solder_mask_margin 0.07)", "(solder_mask_margin 0)")
    };
    for loaded in [load(&small()), old_board()] {
        for change in [str::to_owned, seven as fn(&str) -> String] {
            let mut h = History::new(loaded.board.clone());
            let new = PartUpdate {
                footprint: Some(diode(h.board(), change)),
                fields: fields(&[("Reference", "D1"), ("Value", "BAT54"), ("Maker", "Acme")]),
                ..Default::default()
            };
            let all = Update {
                parts: vec![(0, new.clone())],
                add: vec![(Point::ZERO, new)],
                ..Default::default()
            };
            step(&mut h, update(all));
            let (text, read) = saved_and_read(&loaded, h.board());
            let [old, new] = [&read.board.footprints[0], &read.board.footprints[2]];
            for f in [old, new] {
                let reference = f.properties.iter().find(|p| &*p.name == "Reference").unwrap();
                let drawn = reference.text.as_ref().unwrap();
                assert!(drawn.visible && &*drawn.text == "D1", "{text}");
                assert_eq!(
                    (f.value(), f.property("Maker"), f.pads.len()),
                    ("BAT54", Some("Acme"), 3)
                );
                assert!(f.pads[0].mask_margin != Some(0), "{text}");
            }
        }
    }
}

#[test]
fn an_update_that_does_not_fit_changes_nothing() {
    let mut h = history();
    let bad = [
        Update {
            remove: vec![9],
            ..Default::default()
        },
        Update {
            copper: vec![(Item::Track(0), NetId(99))],
            ..Default::default()
        },
        Update {
            add: vec![(Point::ZERO, PartUpdate::default())],
            ..Default::default()
        },
        Update {
            parts: vec![(
                0,
                PartUpdate {
                    pads: vec![PadUpdate {
                        pad: 9,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            )],
            ..Default::default()
        },
    ];
    for to in bad {
        assert!(h.apply(&update(to)).is_err());
    }
    assert_eq!((h.to_undo(), h.version()), (None, 0));
}

#[test]
#[ignore = "needs KiCad"]
fn kicad_reads_the_parts() {
    for loaded in [load(&small()), old_board()] {
        let mut h = History::new(loaded.board.clone());
        let new = PartUpdate {
            footprint: Some(diode(h.board(), str::to_owned)),
            ..Default::default()
        };
        let all = Update {
            parts: vec![(0, new.clone())],
            add: vec![(Point::ZERO, new)],
            ..Default::default()
        };
        h.apply(&update(all)).unwrap();
        let folder = Folder::new("kicad");
        let path = folder.0.join("a.kicad_pcb");
        let text = written(&loaded, h.board());
        let known: Vec<&str> = text.lines().filter(|l| !l.contains("(future_word")).collect();
        std::fs::write(&path, known.join("\n")).unwrap();
        let out = folder.0.join("out.kicad_pcb");
        std::fs::copy(&path, &out).unwrap();
        assert!(kicad(&["pcb", "upgrade", "--force", &shown(&out)]), "{text}");
        let theirs = load(Path::new(&out)).board;
        let visible = |f: &Footprint| f.properties[0].text.as_ref().is_some_and(|t| t.visible);
        assert!(theirs.footprints.iter().all(|f| visible(f)));
        assert_eq!(theirs.footprints.iter().filter(|f| &*f.library == DIODE).count(), 2);
    }
}
