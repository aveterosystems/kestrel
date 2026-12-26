//! Test points and back drills set by this program on a real board, and the files made of it beside those that KiCad
//! makes of the board as this program saved it.

use std::path::Path;

use ecad_edit::{Command, History, Item, Setting, is_plated_hole};
use ecad_model::{BackDrill, Board, LayerId, PadUse};

use crate::exports::{self, Export};
use crate::{drills, positions, test_netlist};

const BOARD: &str = "demos/kit-dev-coldfire-xilinx_5213/kit-dev-coldfire-xilinx_5213";

#[test]
#[ignore = "needs KiCad and its demo boards"]
fn test_points_and_back_drills_are_made_as_kicad_makes_them() {
    let source = exports::corpus().join(BOARD).with_extension("kicad_pcb");
    let loaded = ecad_kicad::load_board(&source).unwrap();
    let board = marked(&loaded.board);
    let tested = board
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .filter(|p| p.used_as == PadUse::TestPoint);
    let drilled = board.vias.iter().filter(|v| v.machining.is_some()).count();
    println!("{} test points, {drilled} vias back drilled", tested.count());
    let name = "marked_coldfire".to_owned();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kicad-fab").join(&name);
    let _ = std::fs::remove_dir_all(&folder);
    let saved = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("marked")
        .join("board.kicad_pcb");
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    std::fs::write(&saved, ecad_kicad::write_board(&loaded, &board).unwrap().to_bytes()).unwrap();
    let _ = std::fs::copy(source.with_extension("kicad_pro"), saved.with_extension("kicad_pro"));
    let export = Export::of(&saved, name);
    let read = ecad_kicad::load_board(&export.board()).unwrap().board;
    assert_eq!(
        read.vias.iter().filter(|v| v.machining.is_some()).count(),
        drilled,
        "read back"
    );
    // KiCad writes the back drills of vias alone, even in its newest source, so a back drilled pad is never drilled
    // from its files. Ours have them, and are compared without them.
    let pads = drills::compare(&export, &read).expect("KiCad made drill files");
    let compared = drills::compare(&export, &without_pad_back_drills(&read)).unwrap();
    let mut wrong = compared.wrong;
    let drilled_pads = read
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .filter(|p| p.machining.is_some())
        .count();
    assert_eq!(
        pads.holes - compared.holes,
        drilled_pads,
        "the pads drilled from the top are ours alone"
    );
    let (rows, differ) = positions::compare(&export, &read);
    wrong.extend(differ);
    let (lines, differ) = test_netlist::compare(&export, &read).expect("KiCad made a netlist");
    wrong.extend(differ);
    wrong.extend(test_pads_differ(&export, &read));
    println!("{rows} rows of positions, {lines} lines of netlist");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The board with test points on four parts with a hole and two without, and back drills from the top, the bottom and
/// both on the first through vias and on the first part with holes.
fn marked(board: &Board) -> Board {
    let copper: Vec<LayerId> = board.copper().collect();
    let (top, bottom) = (copper[0], copper[copper.len() - 1]);
    let (below_top, above_bottom) = (copper[1], copper[copper.len() - 2]);
    let drill = |width, span| Some(BackDrill { width, span });
    let mut history = History::new(board.clone());
    let mut apply = |items: Vec<Item>, to: Setting| {
        history.apply(&Command::Set { items, to }).unwrap();
    };
    let has_hole = |n: &usize| board.footprints[*n].pads.iter().any(is_plated_hole);
    let parts: Vec<usize> = (0..board.footprints.len())
        .filter(|n| !board.footprints[*n].pads.is_empty())
        .collect();
    let (holed, flat): (Vec<usize>, Vec<usize>) = parts.into_iter().partition(has_hole);
    let marked = holed.iter().take(4).chain(flat.iter().take(2));
    apply(
        marked.map(|&n| Item::Footprint(n as u32)).collect(),
        Setting::TestPoint(true),
    );
    let through: Vec<u32> = (0..board.vias.len() as u32)
        .filter(|&n| board.vias[n as usize].span == (top, bottom))
        .collect();
    let via = |range: std::ops::Range<usize>| through[range].iter().map(|&n| Item::Via(n)).collect::<Vec<_>>();
    let width = |n: u32| board.vias[n as usize].drill + 200_000;
    apply(
        via(0..3),
        Setting::BackDrill(1, drill(width(through[0]), (bottom, above_bottom))),
    );
    apply(
        via(3..6),
        Setting::BackDrill(0, drill(width(through[3]), (top, below_top))),
    );
    apply(
        via(6..7),
        Setting::BackDrill(0, drill(width(through[6]), (top, below_top))),
    );
    apply(
        via(6..7),
        Setting::BackDrill(1, drill(width(through[6]), (bottom, above_bottom))),
    );
    let part = Item::Footprint(holed[0] as u32);
    let hole = board.footprints[holed[0]]
        .pads
        .iter()
        .find(|p| is_plated_hole(p))
        .unwrap()
        .drill
        .unwrap();
    let width = hole.0.min(hole.1) + 200_000;
    apply(vec![part], Setting::BackDrill(0, drill(width, (top, below_top))));
    apply(vec![part], Setting::BackDrill(1, drill(width, (bottom, above_bottom))));
    history.board().clone()
}

fn without_pad_back_drills(board: &Board) -> Board {
    let mut out = board.clone();
    for part in std::sync::Arc::make_mut(&mut out.footprints) {
        std::sync::Arc::make_mut(part)
            .pads
            .iter_mut()
            .for_each(|pad| pad.machining = None);
    }
    out
}

/// How many pads each Gerber file of copper flashes as test pads, ours beside KiCad's.
fn test_pads_differ(export: &Export, board: &Board) -> Vec<String> {
    let set = exports::ours(export, board, &exports::options());
    let count = |text: &str| test_pad_flashes(text);
    let mut wrong = vec![];
    for layer in board.layers.iter().filter(|l| l.name.ends_with(".Cu")) {
        let ours = set.files.iter().find(|f| f.name == exports::file_name(layer));
        let (Some(ours), Some(theirs)) = (ours, export.gerber(layer)) else {
            continue;
        };
        if let Some(folder) = std::env::var_os("DUMP") {
            std::fs::write(Path::new(&folder).join(&ours.name), ours.text()).unwrap();
        }
        let (ours, theirs) = (count(ours.text()), count(&theirs));
        println!("{}: {ours} test pads, KiCad {theirs}", layer.name);
        if ours != theirs {
            wrong.push(format!("{}: {ours} test pads, KiCad {theirs}", layer.name));
        }
    }
    wrong
}

/// The flashes of apertures that are test pads. An aperture's function holds until another is given or it is deleted.
fn test_pad_flashes(text: &str) -> usize {
    let (mut function, mut tested, mut chosen, mut count) = ("", std::collections::HashSet::new(), false, 0);
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("%TA.AperFunction,") {
            function = rest.trim_end_matches("*%");
        } else if line.starts_with("%TD") {
            function = "";
        } else if let Some(rest) = line.strip_prefix("%ADD") {
            let code: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if function == "TestPad" {
                tested.insert(code);
            }
        } else if let Some(code) = line.strip_prefix('D').and_then(|rest| rest.strip_suffix('*')) {
            chosen = tested.contains(code);
        } else if line.ends_with("D03*") && chosen {
            count += 1;
        }
    }
    count
}
