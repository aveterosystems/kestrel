//! Names of parts put at places of their own in one step.

mod common;

use common::*;
use ecad_edit::*;
use ecad_model::*;

const OF_R1: Item = Item::Property(0, 0);

fn to(part: u32, at: Point, angle: f64) -> NamePlace {
    NamePlace {
        part,
        at,
        angle,
        letters: None,
    }
}

fn text(board: &Board, part: usize) -> &Text {
    board.footprints[part].properties[0].text.as_ref().unwrap()
}

/// Where the name of a part is on the board.
fn place(board: &Board, part: usize) -> Point {
    board.footprints[part].place.apply(text(board, part).at)
}

#[test]
fn names_go_to_their_places_in_one_step_while_the_parts_stay() {
    let mut h = history();
    let before = h.board().clone();
    let places = vec![
        to(0, Point::mm(107.0, 101.0), 90.0),
        to(1, Point::mm(133.0, 100.5), 0.0),
    ];
    let outcome = step(&mut h, Command::PlaceNames(places.clone()));
    // The connector is locked and turned, and its name is neither.
    assert_eq!(outcome.locked, []);
    assert_eq!(h.labels().collect::<Vec<_>>(), ["Place names"]);
    for (n, wanted) in places.iter().enumerate() {
        assert_eq!(
            (place(h.board(), n), text(h.board(), n).angle),
            (wanted.at, wanted.angle)
        );
        assert_eq!(h.board().footprints[n].place, before.footprints[n].place);
        assert_eq!(h.board().footprints[n].pads, before.footprints[n].pads);
    }
}

#[test]
fn smaller_letters_are_saved_and_read_again() {
    let loaded = load(&small());
    let smaller = NamePlace {
        letters: Some((mm(0.8), mm(0.12))),
        ..to(0, Point::mm(107.0, 101.0), 90.0)
    };
    let board = edited(&loaded, &[Command::PlaceNames(vec![smaller])]);
    let folder = Folder::new("names");
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, written(&loaded, &board)).unwrap();
    let again = load(&path).board;
    let style = &text(&again, 0).style;
    assert_eq!((style.size, style.thickness), ((mm(0.8), mm(0.8)), Some(mm(0.12))));
    assert_eq!((place(&again, 0), text(&again, 0).angle), (smaller.at, 90.0));
    assert_eq!(text(&again, 1), text(&loaded.board, 1));
}

#[test]
fn a_locked_name_stays_and_is_told() {
    let mut h = history();
    let lock = Command::Lock {
        items: vec![OF_R1],
        locked: true,
    };
    step(&mut h, lock);
    let before = text(h.board(), 0).clone();
    let place = to(0, Point::mm(107.0, 101.0), 90.0);
    let outcome = h.apply(&Command::PlaceNames(vec![place])).unwrap();
    assert_eq!((outcome.locked, text(h.board(), 0)), (vec![OF_R1], &before));
}

#[test]
fn odd_places_and_parts_without_a_name_are_refused() {
    let mut board = history().board().clone();
    let at = Point::mm(107.0, 101.0);
    let no_height = NamePlace {
        letters: Some((0, 0)),
        ..to(0, at, 0.0)
    };
    for odd in [to(99, at, 0.0), to(0, at, f64::NAN), no_height] {
        assert!(Command::PlaceNames(vec![odd]).on(&board).is_err(), "{odd:?}");
    }
    let parts = std::sync::Arc::make_mut(&mut board.footprints);
    std::sync::Arc::make_mut(&mut parts[0]).properties[0].text = None;
    assert_eq!(name_of_part(&board, 0), None);
    assert!(Command::PlaceNames(vec![to(0, at, 0.0)]).on(&board).is_err());
}
