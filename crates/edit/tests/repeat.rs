//! Laying parts out as others are.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use common::*;
use ecad_edit::*;
use ecad_model::*;

/// Three amplifiers, each with U, R from its output to its input, and C from its output to ground. The first has a track
/// on its output, a via to ground beside C1 and a line on the silkscreen.
fn amplifiers() -> Board {
    load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files/amplifiers.kicad_pcb")).board
}

fn first(board: &Board) -> Block {
    let parts = ["U1", "R1", "C1"].map(|name| number(board, name));
    let items = parts.map(Item::Footprint).into_iter();
    let others = [Item::Track(0), Item::Track(1), Item::Via(0), Item::Shape(0)];
    Block::new(board, &items.chain(others).collect::<Vec<_>>()).unwrap()
}

fn number(board: &Board, name: &str) -> u32 {
    board.footprints.iter().position(|f| f.reference() == name).unwrap() as u32
}

fn names(board: &Board, twin: &Twin) -> Vec<String> {
    let name = |&n: &u32| board.footprints[n as usize].reference().to_owned();
    twin.parts.iter().map(name).collect()
}

fn net(board: &Board, net: NetId) -> &str {
    &board.nets[net.0 as usize].name
}

#[test]
fn parts_that_are_joined_alike_are_found() {
    let board = amplifiers();
    let block = first(&board);
    assert_eq!(block.main(), number(&board, "U1"));
    let twins = block.twins().unwrap();
    let all: Vec<_> = twins.iter().map(|twin| names(&board, twin)).collect();
    assert_eq!(all, [["U2", "R2", "C2"], ["U3", "R3", "C3"]]);
    assert!(twins.iter().all(|twin| !block.is_routed(&board, twin)));
}

#[test]
fn what_is_joined_otherwise_is_no_twin() {
    // R3 goes to ground instead of the input, and nothing stands for R1 there.
    let mut board = amplifiers();
    let ground = board.net("GND").unwrap();
    let r3 = number(&board, "R3");
    Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[r3 as usize]).pads[1].net = ground;
    let twins = first(&board).twins().unwrap();
    assert_eq!(twins.len(), 1);
    let r2 = number(&board, "R2");
    Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[r2 as usize]).pads[1].net = ground;
    assert_eq!(first(&board).twins(), Err(Some(number(&board, "R1"))));
}

#[test]
fn twins_get_the_places_and_tracks_of_the_block() {
    let mut history = History::new(amplifiers());
    let u3 = Item::Footprint(number(history.board(), "U3"));
    let turned = Command::Rotate {
        items: vec![u3],
        angle: 90.0,
        about: Pivot::Each,
    };
    step(&mut history, turned);
    let over = Command::TurnOver {
        items: vec![u3],
        about: Pivot::Each,
    };
    step(&mut history, over);
    let block = Arc::new(first(history.board()));
    let twins = block.twins().unwrap();
    let repeat = Command::RepeatLayout {
        block: block.clone(),
        twins: twins.clone(),
    };
    let before = history.board().clone();
    let outcome = step(&mut history, repeat.clone());
    assert!(outcome.locked.is_empty());
    let board = history.board().clone();
    let at = |name: &str| part(&board, name).place.at;
    // The main parts stay, and the others are where they are beside U1.
    assert_eq!(
        (at("U2"), at("R2"), at("C2")),
        (Point::mm(20., 50.), Point::mm(30., 50.), Point::mm(30., 55.))
    );
    let (u3, was) = (part(&board, "U3"), part(&before, "U3"));
    assert_eq!((u3.place, u3.side), (was.place, Side::Bottom));
    assert_eq!(part(&board, "R3").side, Side::Bottom);
    assert_eq!((board.tracks.len(), board.vias.len(), board.shapes.len()), (6, 3, 3));
    // Every new track starts and ends on pads of its own net, whatever way its block is turned.
    let bottom = board.layer("B.Cu").unwrap();
    let joined = |track: &Track| {
        let TrackShape::Line { start, .. } = track.shape else {
            return false;
        };
        board.footprints.iter().any(|part| {
            let mut pads = part.pads.iter().filter(|pad| pad.net == track.net);
            pads.any(|pad| part.place.apply(pad.at).distance(start) < 1000.0)
        })
    };
    assert!(board.tracks.iter().all(joined));
    let nets: BTreeSet<&str> = board.tracks.iter().map(|track| net(&board, track.net)).collect();
    assert_eq!(nets, BTreeSet::from(["GND", "OUTA", "OUTB", "OUTC"]));
    assert_eq!(board.tracks.iter().filter(|track| track.layer == bottom).count(), 2);

    // Doing it again after a change of the block takes the old tracks away, and nothing is there twice.
    let block = Arc::new(first(&board));
    let again = block.twins().unwrap();
    assert_eq!(again, twins);
    assert!(again.iter().all(|twin| block.is_routed(&board, twin)));
    step(&mut history, Command::RepeatLayout { block, twins });
    let board = history.board();
    assert_eq!((board.tracks.len(), board.vias.len(), board.shapes.len()), (6, 3, 3));
}

/// The first amplifier is taken from a board of its own to one with four copper layers, other names for the nets and no
/// tracks.
#[test]
fn a_layout_goes_onto_another_board() {
    let block = Arc::new(first(&amplifiers()));
    let folder = std::env::temp_dir().join(format!("ecad-other-board-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files/amplifiers.kicad_pcb"));
    let inner = "\"F.Cu\" signal)\n(4 \"In1.Cu\" signal)\n(6 \"In2.Cu\" signal)";
    let text = text
        .unwrap()
        .replacen("\"F.Cu\" signal)", inner, 1)
        .replace("\"OUTB\"", "\"Left\"")
        // Another project calls the library something else.
        .replace("(footprint \"Small:", "(footprint \"Other:");
    let path = folder.join("other.kicad_pcb");
    std::fs::write(&path, text).unwrap();
    let mut history = History::new(load(&path).board);
    std::fs::remove_dir_all(&folder).unwrap();
    let copper = (0..history.board().tracks.len() as u32).map(Item::Track);
    let drawn = (0..history.board().shapes.len() as u32).map(Item::Shape);
    let items = copper.chain(drawn).chain([Item::Via(0)]).collect();
    step(&mut history, Command::Delete { items });
    let before = history.board().clone();
    assert_eq!(before.copper().count(), 4);

    let twins = block.twins_on(&before).unwrap();
    let all: Vec<_> = twins.iter().map(|twin| names(&before, twin)).collect();
    assert_eq!(all, [["U1", "R1", "C1"], ["U2", "R2", "C2"], ["U3", "R3", "C3"]]);
    assert!(twins.iter().all(|twin| !block.is_routed(&before, twin)));
    let second = vec![twins[1].clone()];
    step(&mut history, Command::RepeatLayout { block, twins: second });
    let board = history.board();
    assert_eq!((board.tracks.len(), board.vias.len(), board.shapes.len()), (2, 1, 1));
    assert_eq!(board.nets.len(), before.nets.len(), "no net came with it");
    let nets: BTreeSet<&str> = board.tracks.iter().map(|track| net(board, track.net)).collect();
    assert_eq!(nets, BTreeSet::from(["GND", "Left"]));
    assert_eq!(net(board, board.vias[0].net), "GND");
    assert_eq!(part(board, "R2").place.at, Point::mm(30., 50.));
    let named = |layer: LayerId| &*board.layers[layer.0 as usize].name;
    assert_eq!(named(board.shapes[0].layer), "F.SilkS");
    let texts = |name: &str| -> Vec<LayerId> {
        let properties = part(board, name).properties.iter();
        properties.filter_map(|p| Some(p.text.as_ref()?.layer)).collect()
    };
    assert_eq!(texts("R2"), texts("R3"), "on the layers of this board");
}

#[test]
fn a_twin_with_a_locked_part_stays_as_it_is() {
    let mut history = History::new(amplifiers());
    let c2 = Item::Footprint(number(history.board(), "C2"));
    let lock = Command::Lock {
        items: vec![c2],
        locked: true,
    };
    step(&mut history, lock);
    let block = Arc::new(first(history.board()));
    let twins = block.twins().unwrap();
    let outcome = step(&mut history, Command::RepeatLayout { block, twins });
    assert_eq!(outcome.locked, [c2]);
    assert_eq!(history.board().tracks.len(), 4);
    assert_eq!(part(history.board(), "R2").place.at, Point::mm(30., 50.));
}

#[test]
fn equal_parts_are_told_apart_by_how_the_others_are_numbered() {
    // R11, R13 and R14 are joined to ground alone, so either of the last two would do for U2.
    let mut board = amplifiers();
    let ground = board.net("GND").unwrap();
    let new = [("C1", "R11"), ("R2", "R4"), ("C2", "R14"), ("C3", "R13")];
    for (old, name) in new {
        let n = number(&board, old) as usize;
        let part = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[n]);
        let reference = part
            .properties
            .iter_mut()
            .find(|property| &*property.name == "Reference");
        reference.unwrap().value = name.into();
        if name.len() == 3 {
            part.pads.iter_mut().for_each(|pad| pad.net = ground);
        }
    }
    let items = ["U1", "R1", "R11"].map(|name| Item::Footprint(number(&board, name)));
    let twins = Block::new(&board, &items).unwrap().twins().unwrap();
    let all: Vec<_> = twins.iter().map(|twin| names(&board, twin)).collect();
    assert_eq!(all[0][0], "U2");
    assert_eq!(all[0][1..], ["R4", "R14"]);
    assert_eq!(all[1][1..], ["R3", "R13"]);
}

#[test]
fn rule_areas_are_repeated_once_and_rooms_not_at_all() {
    let mut history = History::new(amplifiers());
    let layers: LayerSet = history.board().copper().collect();
    let ring = || vec![Point::mm(18., 18.), Point::mm(35., 18.), Point::mm(35., 28.)];
    let no_vias = Keepout {
        vias: true,
        ..Default::default()
    };
    for forbids in [Keepout::default(), no_vias] {
        let area = New::area(layers, NetId::NONE, ring(), Some(forbids));
        step(&mut history, Command::Add(vec![area]));
    }
    for _ in 0..2 {
        let parts = ["U1", "R1", "C1"].map(|name| Item::Footprint(number(history.board(), name)));
        let block = Block::new(history.board(), &[&parts[..], &[Item::Zone(0), Item::Zone(1)]].concat()).unwrap();
        assert_eq!(block.others(), [Item::Zone(1)]);
        let (block, twins) = (Arc::new(block.clone()), block.twins().unwrap());
        step(&mut history, Command::RepeatLayout { block, twins });
        assert_eq!(history.board().zones.len(), 4);
    }
}

/// The parts of a sheet that is used several times are twins of each other, as the paths of their symbols say.
#[test]
#[ignore = "needs the corpus"]
fn repeated_sheets_are_found_on_real_boards() {
    let mut count = 0;
    for path in boards() {
        let board = load(&path).board;
        // By the symbol of a sheet, the uses of that sheet with all their parts.
        let mut uses: BTreeMap<&str, Vec<(u32, &str)>> = BTreeMap::new();
        for (n, part) in (0..).zip(&*board.footprints) {
            if let Some((sheet, symbol)) = part.path.as_deref().and_then(|path| path.rsplit_once('/')) {
                uses.entry(sheet).or_default().push((n, symbol));
            }
        }
        let symbols = |parts: &[(u32, &str)]| parts.iter().map(|part| part.1.to_owned()).collect::<BTreeSet<_>>();
        let mut kinds: BTreeMap<BTreeSet<String>, Vec<Vec<u32>>> = BTreeMap::new();
        for parts in uses.values().filter(|parts| parts.len() > 1) {
            let mut parts = parts.clone();
            parts.sort_by_key(|part| part.1);
            let list = kinds.entry(symbols(&parts)).or_default();
            list.push(parts.iter().map(|part| part.0).collect());
        }
        for mut all in kinds.into_values().filter(|all| all.len() > 1) {
            let first = all.remove(0);
            let items: Vec<Item> = first.iter().copied().map(Item::Footprint).collect();
            let block = Block::new(&board, &items).unwrap();
            let started = std::time::Instant::now();
            let found = block.twins().unwrap_or_default();
            let taken = started.elapsed();
            let as_listed = |twin: &Twin| -> Vec<u32> {
                let by: BTreeMap<u32, u32> = block.parts().iter().copied().zip(twin.parts.iter().copied()).collect();
                first.iter().map(|part| by[part]).collect()
            };
            let found: Vec<Vec<u32>> = found.iter().map(as_listed).collect();
            // Without the sheets, as on a board that was drawn flat, only the joins and numbers tell.
            let mut flat = board.clone();
            for part in Arc::make_mut(&mut flat.footprints) {
                Arc::make_mut(part).path = None;
            }
            let flat = Block::new(&flat, &items).unwrap().twins().unwrap_or_default();
            let whole = |parts: &[u32]| parts.iter().copied().collect::<BTreeSet<_>>();
            let flat: Vec<_> = flat.iter().map(|twin| whole(&twin.parts)).collect();
            let flat = all.iter().filter(|parts| flat.contains(&whole(parts))).count();
            if path.to_string_lossy().contains("multichannel_mixer") {
                assert_eq!(flat, all.len(), "{} is numbered channel by channel", path.display());
            }
            let right = all.iter().filter(|parts| found.contains(parts)).count();
            println!(
                "{}: {} parts, {right} of {} uses, {flat} when flat, {} found, {taken:?}",
                path.display(),
                first.len(),
                all.len(),
                found.len()
            );
            count += right;
        }
    }
    assert!(count > 0);
}
