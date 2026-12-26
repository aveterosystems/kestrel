//! Two versions of KiCad's multichannel demo: before and after it was routed. The counts were found apart from this
//! crate, by the uuids of the items in the two files.
//!
//! Needs the corpus from `scripts/corpus.sh`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ecad_compare::{How, Kind, board::Version, boards};

#[test]
#[ignore = "needs the corpus"]
fn routing_the_multichannel_demo_is_counted_by_uuid() {
    let folder = corpus().join("demos/multichannel");
    let before = ecad_kicad::load_board(&folder.join("multichannel_mixer-unrouted.kicad_pcb")).unwrap();
    let now = ecad_kicad::load_board(&folder.join("multichannel_mixer.kicad_pcb")).unwrap();
    let found = boards(
        Version {
            board: &before.board,
            tree: Some(&before.tree),
        },
        Version {
            board: &now.board,
            tree: Some(&now.tree),
        },
    );
    let mut counts: BTreeMap<(Kind, How), usize> = BTreeMap::new();
    for difference in &found {
        *counts.entry((difference.kind, difference.how)).or_default() += 1;
    }
    for ((kind, how), n) in &counts {
        println!("{kind:?} {how:?}: {n}");
    }
    let count = |kind, how| counts.get(&(kind, how)).copied().unwrap_or(0);
    // Every footprint comes from the project's own library now, and 19 of them moved as well.
    assert_eq!(count(Kind::Part, How::Changed), 114);
    let parts = found.iter().filter(|d| d.kind == Kind::Part);
    assert_eq!(parts.clone().filter(|d| d.what.contains("moved")).count(), 19);
    for part in parts.clone() {
        assert!(part.what.starts_with("Footprint "), "{}: {}", part.name, part.what);
    }
    assert_eq!((count(Kind::Part, How::Added), count(Kind::Part, How::Removed)), (0, 0));
    assert_eq!(
        (count(Kind::Track, How::Added), count(Kind::Track, How::Removed)),
        (564, 128)
    );
    assert_eq!((count(Kind::Via, How::Added), count(Kind::Via, How::Removed)), (25, 15));
    assert_eq!((count(Kind::Area, How::Added), count(Kind::Area, How::Removed)), (5, 4));
}

fn corpus() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let corpus = std::env::var_os("ECAD_CORPUS").map_or(home.join(".cache/ecad-corpus"), PathBuf::from);
    corpus.join("kicad")
}

/// A real board edited here, saved, and read again, against the file it came from: exactly what was done is found,
/// as the uuids of what stayed survive the save. The new via has no uuid until it is saved, and is new either way.
#[test]
#[ignore = "needs the corpus"]
fn a_saved_edit_is_found_exactly() {
    use ecad_edit::{Command, Item, New, Setting};
    use ecad_model::{MM, Point};

    let path = corpus().join("demos/pic_programmer/pic_programmer.kicad_pcb");
    let loaded = ecad_kicad::load_board(&path).unwrap();
    let board = &loaded.board;
    let part = board.footprints.iter().position(|f| f.reference() == "R1").unwrap() as u32;
    let mut via = board.vias.first().cloned().unwrap();
    via.at = via.at + Point::new(3 * MM, 3 * MM);
    via.src = None;
    let steps = [
        Command::Move {
            items: vec![Item::Footprint(part)],
            by: Point::new(MM, 0),
        },
        Command::Set {
            items: vec![Item::Footprint(part)],
            to: Setting::Value("4k7".into()),
        },
        Command::Delete {
            items: vec![Item::Track(0)],
        },
        Command::Add(vec![New::Via(via)]),
    ];
    let edited = steps.iter().fold(board.clone(), |b, step| step.on(&b).unwrap().board);
    let written = ecad_kicad::write_board(&loaded, &edited).unwrap();
    let copy = Path::new(env!("CARGO_TARGET_TMPDIR")).join("edited.kicad_pcb");
    std::fs::write(&copy, written.to_bytes()).unwrap();
    let again = ecad_kicad::load_board(&copy).unwrap();
    let found = boards(
        Version {
            board,
            tree: Some(&loaded.tree),
        },
        Version {
            board: &again.board,
            tree: Some(&again.tree),
        },
    );
    let said: Vec<_> = found
        .iter()
        .map(|d| (d.kind, d.how, d.name.as_str(), d.what.as_str()))
        .collect();
    let track = board.tracks[0];
    let track_name = format!(
        "Track on {}, {}",
        board.layers[track.layer.0 as usize].name, board.nets[track.net.0 as usize].name
    );
    let via_name = format!("Via, {}", board.nets[board.vias[0].net.0 as usize].name);
    let value = board.footprints[part as usize].value().to_owned();
    assert_eq!(
        said,
        [
            (
                Kind::Part,
                How::Changed,
                "R1",
                format!("Value {value} to 4k7, moved 1 mm").as_str()
            ),
            (Kind::Track, How::Removed, track_name.as_str(), ""),
            (Kind::Via, How::Added, via_name.as_str(), ""),
        ]
    );
    // The same before it is saved, as the app compares the board it has open with the file it read.
    let unsaved = boards(
        Version {
            board,
            tree: Some(&loaded.tree),
        },
        Version {
            board: &edited,
            tree: Some(&loaded.tree),
        },
    );
    assert_eq!(
        unsaved
            .iter()
            .map(|d| (d.kind, d.how, d.what.as_str()))
            .collect::<Vec<_>>(),
        said.iter().map(|s| (s.0, s.1, s.3)).collect::<Vec<_>>()
    );
}

/// The two schematics of KiCad's ecc83 demo. The counts are from `kicad-cli sch export netlist` of each, matched by
/// the uuid path of each part: four parts were drawn anew, seven have another footprint, and two nets join other pins.
#[test]
#[ignore = "needs the corpus"]
fn the_ecc83_revisions_differ_as_kicads_netlists_do() {
    let folder = corpus().join("demos/ecc83");
    let before = ecad_kicad::load_schematic(&folder.join("ecc83-pp.kicad_sch"))
        .unwrap()
        .schematic;
    let now = ecad_kicad::load_schematic(&folder.join("ecc83-pp_v2.kicad_sch"))
        .unwrap()
        .schematic;
    let found = ecad_compare::schematics(&before, &now);
    let count = |kind, how| found.iter().filter(|d| d.kind == kind && d.how == how).count();
    for d in &found {
        println!("{:?} {:?} {}: {}", d.kind, d.how, d.name, d.what);
    }
    assert_eq!(count(Kind::Part, How::Removed), 4);
    assert_eq!(count(Kind::Part, How::Added), 4);
    assert_eq!(count(Kind::Part, How::Changed), 7);
    assert_eq!(count(Kind::Net, How::Changed), 2);
    assert_eq!(count(Kind::Net, How::Added) + count(Kind::Net, How::Removed), 0);
    let footprints = found.iter().filter(|d| d.kind == Kind::Part && d.how == How::Changed);
    assert!(footprints.clone().all(|d| d.what.starts_with("Footprint ")));
    let u1 = footprints.clone().find(|d| d.name == "U1").unwrap();
    assert_eq!(
        u1.what,
        "Footprint Footprints:Valve_ECC-83-1 to Footprints:Valve_ECC-83-2"
    );
}
