//! Markings: the texts that the program writes by itself, told apart from the user's when a board is saved and read.

mod common;

use common::*;
use ecad_edit::*;
use ecad_model::*;

const UUID: u128 = MARKING_TAG << 80 | 0x8123_8456_0000_0000_0007;

fn text(board: &Board, says: &str) -> Text {
    Text {
        text: says.into(),
        at: Point::mm(105.0, 104.0),
        layer: board.layer("F.SilkS").unwrap(),
        visible: true,
        src: None,
        ..board.footprints[0].properties[0].text.clone().unwrap()
    }
}

fn read_again(loaded: &ecad_kicad::LoadedBoard, board: &Board, name: &str) -> ecad_kicad::LoadedBoard {
    let folder = Folder::new(name);
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, written(loaded, board)).unwrap();
    load(&path)
}

fn markings(board: &Board) -> Vec<(&str, u128)> {
    let marking = |t: &'_ Text| board.markings.get(&t.src?).copied();
    let texts = board.texts.iter();
    texts.filter_map(|t| Some((&*t.text, marking(t)?))).collect()
}

#[test]
fn a_marking_is_one_still_after_saving_and_a_copy_of_it_is_the_users() {
    let loaded = load(&small());
    let add = Command::Mark {
        remove: vec![],
        add: vec![(text(&loaded.board, "COM"), UUID)],
    };
    let mine = Command::Add(vec![New::Text(text(&loaded.board, "MINE"))]);
    let board = edited(&loaded, &[add, mine]);
    assert_eq!(markings(&board), [("COM", UUID)]);
    let again = read_again(&loaded, &board, "markings");
    assert_eq!(markings(&again.board), [("COM", UUID)]);

    let at = again.board.texts.iter().position(|t| &*t.text == "COM").unwrap() as u32;
    let copy = Command::Duplicate {
        items: vec![Item::Text(at)],
        by: Point::mm(3.0, 0.0),
    };
    let copied = edited(&again, &[copy]);
    assert_eq!(markings(&read_again(&again, &copied, "markings-copied").board).len(), 1);

    let other = Command::Mark {
        remove: vec![at],
        add: vec![(text(&again.board, "NO"), UUID)],
    };
    let mut history = History::new(again.board.clone());
    history.apply(&other).unwrap();
    assert_eq!(markings(history.board()), [("NO", UUID)]);
    history.undo();
    assert_eq!(markings(history.board()), [("COM", UUID)]);
}

#[test]
fn a_hidden_name_is_hidden_in_the_file_too() {
    let loaded = load(&small());
    let board = edited(&loaded, &[Command::HideNames(vec![0])]);
    let is_shown = |board: &Board, n: usize| board.footprints[n].properties[0].text.as_ref().unwrap().visible;
    let again = read_again(&loaded, &board, "hidden").board;
    assert!(!is_shown(&again, 0) && is_shown(&again, 1));
    let board = edited(&loaded, &[Command::HideNames(vec![0]), Command::ShowNames(vec![0])]);
    assert!(is_shown(&read_again(&loaded, &board, "shown").board, 0));
    let hidden = read_again(
        &loaded,
        &edited(&loaded, &[Command::HideNames(vec![0])]),
        "hidden-first",
    );
    let board = edited(&hidden, &[Command::ShowNames(vec![0])]);
    assert!(is_shown(&read_again(&hidden, &board, "shown-later").board, 0));
}

/// KiCad 7 has the word by itself, among the effects or beside them.
#[test]
fn a_name_that_was_hidden_in_an_old_file_is_shown_in_it() {
    let folder = Folder::new("hidden-old");
    for (n, (beside, among)) in [(" hide", ""), ("", " hide"), ("", " (hide yes)")]
        .into_iter()
        .enumerate()
    {
        let path = folder.0.join(format!("{n}.kicad_pcb"));
        let file = format!(
            "(kicad_pcb (version 20221018) (generator pcbnew) (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) \
             (37 \"F.SilkS\" user)) (footprint \"R\" (layer \"F.Cu\") (at 10 10) (fp_text reference \"R1\" (at 0 0) \
             (layer \"F.SilkS\"){beside} (effects (font (size 1 1) (thickness 0.15)){among}))))"
        );
        std::fs::write(&path, file).unwrap();
        let loaded = load(&path);
        let is_shown = |board: &Board| board.footprints[0].properties[0].text.as_ref().unwrap().visible;
        assert!(!is_shown(&loaded.board));
        let board = edited(&loaded, &[Command::ShowNames(vec![0])]);
        assert!(is_shown(&read_again(&loaded, &board, "shown-old").board));
    }
}
