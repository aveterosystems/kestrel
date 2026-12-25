use std::sync::Arc;

use ecad_model::{Pad, Side};

use super::*;
use crate::parts::{
    Column, ListChoice,
    tests::{board, part},
};

fn list(board: &Board) -> PartsList {
    let choice = ListChoice {
        columns: vec![Column::References, Column::Value],
        ..Default::default()
    };
    PartsList::new(board, &choice, None)
}

#[test]
fn ticks_hold_by_reference_and_value() {
    let old = board([part("R1", "1k", &[]), part("R2", "1k", &[]), part("R3", "2k", &[])]);
    let mut placed = Placed::default();
    old.footprints.iter().for_each(|part| placed.set(&old, part, true));
    // The parts stand in another order now, one has another value and one is new.
    let new = board([
        part("R4", "1k", &[]),
        part("R3", "2k", &[]),
        part("R1", "4k7", &[]),
        part("R2", "1k", &[]),
    ]);
    assert_eq!(placed.left(&new, &[0, 1, 2, 3]), [0, 2]);
    assert_eq!(placed.count(&new, &list(&new)), (2, 4));
    // What is kept between runs is the same after reading it back.
    let kept = serde_json::to_string(&placed).unwrap();
    assert_eq!(kept, r#"{"R1":"1k","R2":"1k","R3":"2k"}"#);
    assert_eq!(serde_json::from_str::<Placed>(&kept).unwrap(), placed);
    placed.set(&new, &new.footprints[1], false);
    assert_eq!(placed.left(&new, &[0, 1, 2, 3]), [0, 1, 2]);
}

#[test]
fn a_part_whose_value_comes_from_the_project_is_placed_again_once_that_changes() {
    let with = |load: &str| {
        let mut board = board([part("R1", "${LOAD}", &[])]);
        board.variables = Arc::new([("LOAD".into(), load.into())].into());
        board
    };
    let (old, new) = (with("1k"), with("2k"));
    let mut placed = Placed::default();
    placed.set(&old, &old.footprints[0], true);
    assert_eq!((placed.left(&old, &[0]), placed.left(&new, &[0])), (vec![], vec![0]));
}

#[test]
fn the_next_line_is_one_with_work_left() {
    // Three lines: R1 and R2, then R3, then R4.
    let board = board([
        part("R1", "1k", &[]),
        part("R2", "1k", &[]),
        part("R3", "2k", &[]),
        part("R4", "3k", &[]),
    ]);
    let list = list(&board);
    let mut placed = Placed::default();
    let next = |placed: &Placed, order: &[usize], at| placed.next_line(&board, &list, order, at);
    let all = [0, 1, 2];
    assert_eq!(next(&placed, &all, None), Some(0));
    assert_eq!(next(&placed, &all, Some(0)), Some(1));
    placed.set(&board, &board.footprints[2], true);
    assert_eq!(next(&placed, &all, Some(0)), Some(2));
    // One of two is not the whole line, and after the last line it starts again.
    placed.set(&board, &board.footprints[0], true);
    assert_eq!(next(&placed, &all, Some(2)), Some(0));
    // Only the lines on show, in the order they have there.
    assert_eq!(next(&placed, &[2, 0], Some(2)), Some(0));
    assert_eq!(next(&placed, &[1], Some(0)), None);
    placed.set(&board, &board.footprints[1], true);
    placed.set(&board, &board.footprints[3], true);
    assert_eq!(next(&placed, &all, Some(1)), None);
    assert_eq!(placed.count(&board, &list), (4, 4));
}

#[test]
fn a_first_pad_is_shown_where_the_way_round_matters() {
    let pad = |number: &str| Pad {
        number: number.into(),
        ..Pad::default()
    };
    let first = |reference: &str, library: &str, numbers: &[&str]| {
        let mut part = part(reference, "", &[]);
        part.library = library.into();
        part.side = Side::Top;
        part.pads = numbers.iter().map(|n| pad(n)).collect();
        first_pad(&part)
    };
    assert_eq!(first("U1", "SOIC-8", &["8", "", "1", "2"]), Some(2));
    assert_eq!(first("U2", "BGA", &["A2", "A1", "B1"]), Some(1));
    assert_eq!(first("D1", "D_SOD-123", &["2", "1"]), Some(1));
    assert_eq!(first("R1", "R_0402", &["1", "2"]), None);
    assert_eq!(first("RN1", "R_Array", &["1", "2", "3", "4"]), Some(0));
    assert_eq!(first("C1", "Capacitor_SMD:C_0402", &["1", "2"]), None);
    assert_eq!(first("C2", "Capacitor_THT:CP_Radial_D5", &["1", "2"]), Some(0));
    assert_eq!(first("J1", "Wires", &["+", "-"]), None);
}
