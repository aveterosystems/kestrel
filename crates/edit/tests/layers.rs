//! Copper layers added and removed, in the file and on everything that is in it.

mod common;

use std::{collections::BTreeMap, path::Path};

use common::{
    compare::{assert_same, assert_same_but_names},
    *,
};
use ecad_edit::*;
use ecad_kicad::{LoadedBoard, relayer};
use ecad_model::*;

/// Has something of each kind that says which layer it is on.
const TEXT: &str = r#"(kicad_pcb
	(version 20260206)
	(general
		(thickness 1.2)
	)
	(layers
		(0 "F.Cu" signal "Top")
		(4 "In1.Cu" power "GND")
		(6 "In2.Cu" signal)
		(2 "B.Cu" signal)
		(1 "F.Mask" user)
	)
	(setup
		(stackup
			(layer "F.Cu"
				(type "copper")
				(thickness 0.035)
			)
			(layer "dielectric 1"
				(type "prepreg")
				(thickness 0.1)
				(material "7628")
			)
			(layer "In1.Cu"
				(type "copper")
				(thickness 0.018)
			)
			(layer "dielectric 2"
				(type "core")
				(thickness 0.4 locked) addsublayer
				(thickness 0.5)
			)
			(layer "In2.Cu"
				(type "copper")
				(thickness 0.018)
			)
			(layer "dielectric 3"
				(type "prepreg")
				(thickness 0.1)
				(material "7628")
			)
			(layer "B.Cu"
				(type "copper")
				(thickness 0.035)
			)
			(copper_finish "ENIG")
		)
		(pcbplotparams
			(layerselection 0x00000000_00000000_00000000_00000035)
			(plot_on_all_layers_selection 0x00000000_00000000_00000000_00000040)
		)
	)
	(footprint "one"
		(layer "F.Cu")
		(uuid "00000000-0000-0000-0000-0000000000f1")
		(at 0 0)
		(property "Reference" "In2.Cu"
			(at 0 0)
			(layer "F.Cu")
		)
		(pad "1" thru_hole circle
			(at 0 0)
			(size 1 1)
			(drill 0.5)
			(layers "*.Cu" "*.Mask")
			(remove_unused_layers yes)
			(zone_layer_connections "In1.Cu" "In2.Cu")
			(uuid "00000000-0000-0000-0000-0000000000f2")
			(padstack
				(mode custom)
				(layer "In2.Cu"
					(size 2 2)
				)
			)
		)
	)
	(segment
		(start 0 0)
		(end 1 0)
		(width 0.2)
		(layer "In2.Cu")
		(net "A")
		(uuid "00000000-0000-0000-0000-0000000000a1")
	)
	(segment
		(start 0 0)
		(end 0 1)
		(width 0.2)
		(layer "B.Cu")
		(net "A")
		(uuid "00000000-0000-0000-0000-0000000000a2")
	)
	(via
		(at 0 1)
		(size 0.6)
		(drill 0.3)
		(layers "F.Cu" "B.Cu")
		(net "A")
		(uuid "00000000-0000-0000-0000-0000000000a3")
	)
	(zone
		(net "A")
		(layers "*.Cu")
		(uuid "00000000-0000-0000-0000-0000000000a4")
		(polygon
			(pts
				(xy 0 0) (xy 5 0) (xy 5 5)
			)
		)
		(filled_polygon
			(layer "In2.Cu")
			(pts
				(xy 0 0) (xy 5 0) (xy 5 5)
			)
		)
	)
	(group "both"
		(uuid "00000000-0000-0000-0000-0000000000b1")
		(members "00000000-0000-0000-0000-0000000000a1" "00000000-0000-0000-0000-0000000000a2")
	)
	(group "one"
		(uuid "00000000-0000-0000-0000-0000000000b2")
		(members "00000000-0000-0000-0000-0000000000a1")
	)
)
"#;

fn read(name: &str, text: &str) -> LoadedBoard {
    let folder = Folder::new(name);
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, text).unwrap();
    load(&path)
}

fn carried_out(loaded: &LoadedBoard, board: &Board, plan: &Relayered) -> Result<LoadedBoard, ecad_kicad::Error> {
    carried_out_at("none.kicad_pcb".as_ref(), loaded, board, plan)
}

/// `path` is where the project is that says what class each net is in.
fn carried_out_at(
    path: &Path,
    loaded: &LoadedBoard,
    board: &Board,
    plan: &Relayered,
) -> Result<LoadedBoard, ecad_kicad::Error> {
    let new = relayer(loaded, board, &plan.copper, &plan.sheets, path)?;
    let layers: Vec<&Layer> = new.board.copper().map(|l| &new.board.layers[l.0 as usize]).collect();
    assert_eq!(layers, plan.copper.iter().map(|c| &c.0).collect::<Vec<_>>());
    let sheets: Vec<StackLayer> = plan.sheets.iter().map(|s| s.0.clone()).collect();
    assert_eq!(*new.board.stackup, sheets);
    assert_eq!(new.board.thickness, sheets.iter().map(|s| s.thickness).sum::<Nm>());
    Ok(new)
}

fn text_of(loaded: &LoadedBoard) -> String {
    String::from_utf8(loaded.tree.to_bytes().into_owned()).unwrap()
}

#[test]
fn everything_stays_on_its_layer_when_there_are_more() {
    let loaded = read("more", TEXT);
    let plan = add_layers(&loaded.board, LayerId(0), true).unwrap();
    let new = text_of(&carried_out(&loaded, &loaded.board, &plan).unwrap());
    let sheet = |name: &str| {
        format!("\t\t\t(layer \"{name}\"\n\t\t\t\t(type \"copper\")\n\t\t\t\t(thickness 0.018)\n\t\t\t)\n")
    };
    let prepreg = |n: usize| {
        format!(
            "\t\t\t(layer \"dielectric {n}\"\n\t\t\t\t(type \"prepreg\")\n\t\t\t\t(thickness 0.1)\n\t\t\t\t(material \
             \"7628\")\n\t\t\t)\n"
        )
    };
    let expected = TEXT
        .replace("(thickness 1.2)", "(thickness 1.442)")
        .replace(
            "\t\t(4 \"In1.Cu\" power \"GND\")\n\t\t(6 \"In2.Cu\" signal)\n",
            "\t\t(4 \"In1.Cu\" signal)\n\t\t(6 \"In2.Cu\" power \"GND\")\n\t\t(8 \"In3.Cu\" signal)\n\t\t(10 \"In4.Cu\" \
             signal)\n",
        )
        .replace(
            &format!("{}{}", prepreg(1), sheet("In1.Cu")),
            &[prepreg(1), sheet("In1.Cu"), prepreg(2), sheet("In2.Cu")].concat(),
        )
        .replace("\"dielectric 2\"\n\t\t\t\t(type \"core\")", "\"dielectric 3\"\n\t\t\t\t(type \"core\")")
        .replace(
            &format!("\t\t\t)\n{}{}", sheet("In2.Cu"), prepreg(3)),
            &["\t\t\t)\n".to_owned(), sheet("In3.Cu"), prepreg(4), sheet("In4.Cu"), prepreg(5)].concat(),
        )
        // F, In1 to In4 and B in place of F, In1 and B, and all but the new ones as they were.
        .replace("00000035)", "00000475)")
        .replace("00000040)", "00000100)")
        .replace("(layers \"*.Cu\")", "(layers \"F.Cu\" \"In2.Cu\" \"In3.Cu\" \"B.Cu\")")
        .replace("connections \"In1.Cu\" \"In2.Cu\"", "connections \"In2.Cu\" \"In3.Cu\"")
        .replace("(layer \"In2.Cu\")\n\t\t(net", "(layer \"In3.Cu\")\n\t\t(net")
        .replace("(layer \"In2.Cu\")\n\t\t\t(pts", "(layer \"In3.Cu\")\n\t\t\t(pts")
        .replace("(layer \"In2.Cu\"\n\t\t\t\t\t(size", "(layer \"In3.Cu\"\n\t\t\t\t\t(size");
    pretty(&new, &expected);
}

/// Compares line by line, as the whole is long.
fn pretty(new: &str, expected: &str) {
    for (n, (new, expected)) in new.lines().zip(expected.lines()).enumerate() {
        assert_eq!(new, expected, "line {}", n + 1);
    }
    assert_eq!(new.len(), expected.len());
}

#[test]
fn what_is_on_a_layer_goes_with_it() {
    let loaded = read("fewer", TEXT);
    let plan = remove_layers(&loaded.board, LayerId(1)).unwrap();
    let new = carried_out(&loaded, &loaded.board, &plan).unwrap();
    let text = text_of(&new);
    assert!(!text.contains("(layer \"In"), "{text}");
    assert!(
        text.contains("(layers \"F.Cu\" \"B.Cu\")\n\t\t(uuid"),
        "the area is where it was: {text}"
    );
    assert!(text.contains("\"In2.Cu\"\n"), "a text is no layer: {text}");
    assert!(
        text.contains("(zone_layer_connections)") && text.contains("(thickness 0.4 locked)"),
        "{text}"
    );
    let board = &new.board;
    assert_eq!((board.tracks.len(), board.vias.len(), board.zones.len()), (1, 1, 1));
    assert_eq!((board.tracks[0].layer, board.zones[0].fills.len()), (LayerId(1), 0));
    // The group of what is gone went too, and the other has only what is left.
    assert_eq!(board.groups.len(), 1);
    assert_eq!(board.groups[0].members, [board.tracks[0].src.unwrap()]);
}

#[test]
fn a_layer_that_a_pad_or_a_drill_needs_stays() {
    let plan = |loaded: &LoadedBoard| remove_layers(&loaded.board, LayerId(1)).unwrap();
    for (from, to) in [
        ("(layers \"*.Cu\" \"*.Mask\")", "(layers \"In1.Cu\")"),
        (
            "\t\t\t(layer \"F.Cu\")\n\t\t)\n\t\t(pad",
            "\t\t\t(layer \"In1.Cu\")\n\t\t)\n\t\t(pad",
        ),
        (
            "(net \"A\")\n\t\t(uuid \"00000000-0000-0000-0000-0000000000a3\")",
            "(backdrill (size 1) (layers \"B.Cu\" \"In1.Cu\"))",
        ),
    ] {
        assert!(TEXT.contains(from));
        let loaded = read("needed", &TEXT.replace(from, to));
        assert!(carried_out(&loaded, &loaded.board, &plan(&loaded)).is_err(), "{to}");
    }
    let old = read("old", &TEXT.replace("20260206", "20200901"));
    assert!(
        carried_out(&old, &old.board, &plan(&old)).is_err(),
        "its layers have the user's names"
    );
}

/// Steps before and after more layers go back and forward, and the board can be saved at each.
#[test]
fn more_layers_are_one_step_among_others() {
    let loaded = read("steps", TEXT);
    let mut history = History::new(loaded.board.clone());
    let delete = |n| Command::Delete {
        items: vec![Item::Track(n)],
    };
    history.apply(&delete(1)).unwrap();
    let before = history.board().clone();
    let plan = add_layers(&before, LayerId(0), true).unwrap();
    let more = carried_out(&loaded, &before, &plan).unwrap();
    let change = history.replace(more.board.clone(), history.is_filled(), "Add layers");
    assert!(change.relayered && !change.is_empty() && change.follow(Item::Track(0)).is_none());
    assert_eq!(
        (history.file(), history.board().copper().count(), history.is_filled()),
        (1, 6, false)
    );
    history.apply(&delete(0)).unwrap();
    let after = history.board().clone();
    assert_eq!((history.file(), after.tracks.len()), (1, 0));
    assert!(!written(&more, &after).contains("(segment"));
    history.undo();
    history.undo();
    assert_same(history.board(), &before);
    assert_eq!((history.file(), history.board().copper().count()), (0, 4));
    assert_eq!(history.filled_for().copper().count(), 4);
    assert_eq!(written(&loaded, history.board()), written(&loaded, &before));
    history.undo();
    assert!(history.is_filled() && history.version() == 0);
    history.go_to(3);
    assert_same(history.board(), &after);
    assert_eq!((history.file(), history.filled_for().copper().count()), (1, 6));
}

/// How many things are on each copper layer.
fn on_layers(board: &Board) -> BTreeMap<LayerId, usize> {
    let mut count = BTreeMap::new();
    let mut one = |layer| *count.entry(layer).or_default() += 1;
    board.tracks.iter().for_each(|t| one(t.layer));
    board.shapes.iter().for_each(|s| one(s.layer));
    board.texts.iter().for_each(|t| one(t.layer));
    board.zones.iter().flat_map(|z| &z.fills).for_each(|f| one(f.layer));
    let copper = board.copper().count() as u8;
    count.retain(|l, _| l.0 < copper);
    count
}

/// A board with a stack, and as saved.
fn with_stack(path: &Path) -> Option<(LoadedBoard, Board)> {
    let loaded = load(path);
    if loaded.tree.version() < 20200922 || loaded.board.copper().count() < 2 {
        return None;
    }
    let mut board = loaded.board.clone();
    if board.stackup.is_empty() {
        board = Command::Stack(StackEdit::Start).on(&board).ok()?.board;
    }
    Some((loaded, board))
}

/// Two layers more in every board, with everything where it was, and then the same two gone again.
#[test]
#[ignore = "needs the corpus"]
fn every_board_of_the_corpus_takes_more_layers_and_gives_them_back() {
    let (mut count, mut refused) = (0, 0);
    for path in boards() {
        let Some((loaded, board)) = with_stack(&path) else {
            continue;
        };
        let name = shown(&path);
        let plan = match add_layers(&board, LayerId(0), true) {
            Ok(plan) => plan,
            Err(e) => {
                println!("{name}: {e}");
                refused += 1;
                continue;
            }
        };
        let more = carried_out_at(&path, &loaded, &board, &plan).unwrap_or_else(|e| panic!("{name}: {e}"));
        let now = |old: LayerId| plan.copper.iter().position(|c| c.1 == Some(old)).unwrap() as u8;
        let moved = on_layers(&board).into_iter().map(|(l, n)| (LayerId(now(l)), n));
        assert_eq!(moved.collect::<BTreeMap<_, _>>(), on_layers(&more.board), "{name}");
        let back = remove_layers(&more.board, LayerId(1)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let back = carried_out_at(&path, &more, &more.board, &back).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(back.board.layers, board.layers, "{name}");
        assert_eq!(back.board.nets, board.nets, "{name}");
        println!("{name}");
        assert_same_but_names(&back.board, &board);
        count += 1;
    }
    println!("{count} boards, {refused} refused");
    assert!(count > 100 && refused < 5);
}

/// KiCad reads a board with more and one with fewer layers, and keeps them as they were meant.
#[test]
#[ignore = "needs KiCad and the corpus"]
fn kicad_reads_boards_with_other_layers() {
    let demos = [
        "royalblue54L_feather/RoyalBlue54L-Feather",
        "cm5_minima/CM5_MINIMA_3",
        "pic_programmer/pic_programmer",
    ];
    for demo in demos {
        let (loaded, board) = with_stack(&corpus().join(format!("demos/{demo}.kicad_pcb"))).unwrap();
        let more = add_layers(&board, LayerId(0), true).unwrap();
        let fewer = remove_layers(&board, LayerId(1));
        for plan in [Ok(more), fewer].into_iter().flatten() {
            let new = match carried_out(&loaded, &board, &plan) {
                Ok(new) => new,
                Err(e) => {
                    println!("{demo}: {e}");
                    continue;
                }
            };
            let folder = Folder::new("kicad-layers");
            let path = folder.0.join("a.kicad_pcb");
            std::fs::write(&path, text_of(&new)).unwrap();
            assert!(kicad(&["pcb", "upgrade", "--force", &shown(&path)]), "{demo}");
            let again = load(&path).board;
            assert_eq!(again.layers, new.board.layers, "{demo}");
            assert_eq!(on_layers(&again), on_layers(&new.board), "{demo}");
            let pads = |b: &Board| {
                b.footprints
                    .iter()
                    .flat_map(|f| f.pads.iter().map(|p| p.layers))
                    .collect::<Vec<_>>()
            };
            assert_eq!(pads(&again), pads(&new.board), "{demo}");
            println!("{demo}: {} layers", plan.copper.len());
        }
    }
}
