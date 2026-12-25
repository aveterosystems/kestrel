//! The marks on parts for whoever builds the board: do not place, not in the parts list, not in the position files.

mod common;

use common::*;
use ecad_edit::*;
use ecad_kicad::{load_board, write_board};
use ecad_model::*;

const MARKS: [fn(bool) -> Setting; 3] = [Setting::DoNotFit, Setting::InPartsList, Setting::InPositions];

fn set(items: &[Item], to: Setting) -> Command {
    let items = items.to_vec();
    Command::Set { items, to }
}

/// Whether a part is to be placed, listed and in the position files.
fn says(board: &Board, name: &str) -> [bool; 3] {
    let flags = part(board, name).flags;
    [!flags.do_not_fit, !flags.not_in_bom, !flags.not_in_positions]
}

#[test]
fn a_mark_goes_on_every_part_in_one_step_locked_or_not() {
    let mut h = history();
    let first = part(h.board(), "R1").flags;
    assert!(part(h.board(), "J1").locked);
    let mut wanted = says(h.board(), "R1");
    assert_eq!(says(h.board(), "J1"), wanted);
    for (n, mark) in MARKS.into_iter().enumerate() {
        // `step` takes it back, does it again and compares the boards each time.
        let outcome = step(&mut h, set(&[R1, J1, Item::Track(0)], mark(n == 0)));
        assert_eq!((outcome.change.changed, outcome.locked), (vec![R1, J1], vec![]));
        wanted[n] = false;
        assert_eq!([says(h.board(), "R1"), says(h.board(), "J1")], [wanted; 2]);
        assert_eq!(h.depth(), n + 1);
    }
    for (n, mark) in MARKS.into_iter().enumerate() {
        step(&mut h, set(&[R1], mark(n != 0)));
    }
    assert_eq!(part(h.board(), "R1").flags, first);
    assert_eq!(says(h.board(), "J1"), [false; 3]);
}

#[test]
fn parts_that_differ_become_the_same_and_the_same_again_is_no_step() {
    let mut h = history();
    step(&mut h, set(&[R1], Setting::DoNotFit(true)));
    let outcome = step(&mut h, set(&[R1, J1], Setting::DoNotFit(true)));
    assert_eq!(outcome.change.changed, [J1]);
    let again = h.apply(&set(&[R1, J1], Setting::DoNotFit(true))).unwrap();
    assert!(again.change.is_empty());
    assert_eq!(h.depth(), 2);
}

#[test]
fn only_parts_have_marks() {
    let mut h = history();
    for mark in MARKS {
        assert!(h.apply(&set(&[Item::Track(0), Item::Via(0)], mark(true))).is_err());
    }
}

#[test]
fn each_mark_is_saved_as_one_word_and_read_back() {
    let loaded = load(&small());
    let words = ["dnp", "exclude_from_bom", "exclude_from_pos_files"];
    for (n, mark) in MARKS.into_iter().enumerate() {
        let board = edited(&loaded, &[set(&[R1, J1], mark(n == 0))]);
        let folder = Folder::new("marks");
        let path = folder.0.join("a.kicad_pcb");
        std::fs::write(&path, write_board(&loaded, &board).unwrap().to_bytes()).unwrap();
        let read = load_board(&path).unwrap();
        let mut wanted = says(&loaded.board, "R1");
        wanted[n] = false;
        assert_eq!([says(&read.board, "R1"), says(&read.board, "J1")], [wanted; 2]);
        let count = |text: &str| text.matches(words[n]).count();
        let (old, new) = (written(&loaded, &loaded.board), written(&loaded, &board));
        assert_eq!(count(&new), count(&old) + 2, "{}", words[n]);
        // Taking the mark away again leaves the file as it was.
        let back = edited(&read, &[set(&[R1, J1], mark(n != 0))]);
        let flags = |b: &Board| [part(b, "R1").flags, part(b, "J1").flags];
        assert_eq!(flags(&back), flags(&loaded.board));
        assert_eq!(count(&written(&read, &back)), count(&old));
    }
}
