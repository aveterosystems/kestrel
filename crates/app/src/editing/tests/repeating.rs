//! Parts laid out as the selected ones are, or as a block is, in place and with the pointer.

use std::time::Duration;

use ecad_edit::{Command, History};
use ecad_parts::OwnLibrary;

use super::*;
use crate::parts::places::Places;

const AMPLIFIERS: &str = include_str!("../../../../edit/tests/files/amplifiers.kicad_pcb");

/// Three amplifiers of which the first is laid out, with these things selected.
fn amplifiers<'a>(file: &Copy, chosen: impl FnOnce(&Board) -> Vec<Item>, cx: &'a mut TestAppContext) -> Window<'a> {
    fs::write(file.path(), AMPLIFIERS).unwrap();
    let (view, cx) = window(file, cx);
    view.update(cx, |this, cx| {
        let items = chosen(&this.design.board);
        this.select(Selection::of(items), false, cx);
    });
    (view, cx)
}

fn parts(board: &Board, names: &[&str]) -> Vec<Item> {
    let number = |name: &&str| board.footprints.iter().position(|part| part.reference() == *name);
    let numbers = names.iter().map(|name| number(name).unwrap() as u32);
    numbers.map(Item::Footprint).collect()
}

fn first(board: &Board) -> Vec<Item> {
    let mut items = parts(board, &["U1", "R1", "C1"]);
    items.extend([Item::Track(0), Item::Track(1), Item::Via(0), Item::Shape(0)]);
    items
}

/// Presses a button of the popover once that has opened.
fn press(view: &Entity<Workspace>, cx: &mut VisualTestContext, name: &'static str) {
    std::thread::sleep(Duration::from_millis(300));
    view.update_in(cx, |_, window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is on show"));
    cx.simulate_click(at.center(), NONE);
    cx.run_until_parked();
}

/// How many tracks, vias and drawings there are.
fn counts(view: &Entity<Workspace>, cx: &VisualTestContext) -> (usize, usize, usize) {
    view.read_with(cx, |this, _| {
        let board = this.editing.history.board();
        (board.tracks.len(), board.vias.len(), board.shapes.len())
    })
}

#[gpui::test]
fn chosen_parts_are_laid_out_in_place_as_one_step(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = amplifiers(&file, first, cx);
    run(&view, cx, "replicate");
    press(&view, cx, "twin 0");
    press(&view, cx, "repeathere");
    // U2 was turned off, so only U3 has been laid out.
    assert_eq!(part(&view, cx, "C3"), (70., 55., 0.));
    assert_eq!(counts(&view, cx), (4, 2, 2));
    all_has_caught_up(&view, cx);

    // It has tracks now, so it is offered last and turned off.
    view.update(cx, |this, cx| {
        let items = first(&this.design.board);
        this.select(Selection::of(items), false, cx);
    });
    run(&view, cx, "replicate");
    press(&view, cx, "repeathere");
    assert_eq!(counts(&view, cx), (6, 3, 3));
    cx.simulate_keystrokes("ctrl-z ctrl-z");
    cx.run_until_parked();
    assert_eq!(counts(&view, cx), (2, 1, 1));
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
}

/// The first amplifier alone, as a block of the user.
fn save_first_as_block(file: &Copy) {
    let folder = file.0.join("own/blocks/My_blocks.kicad_blocks/Amplifier.kicad_block");
    fs::create_dir_all(&folder).unwrap();
    let loaded = ecad_kicad::load_board(&file.path()).unwrap();
    let mut history = History::new(loaded.board.clone());
    let keeps = first(history.board());
    let others = (0..9).map(Item::Footprint).filter(|item| !keeps.contains(item));
    let items = others.collect();
    history.apply(&Command::Delete { items }).unwrap();
    let board = ecad_kicad::write_board(&loaded, history.board()).unwrap();
    ecad_kicad::save(&board, &folder.join("Amplifier.kicad_pcb")).unwrap();
}

#[gpui::test]
fn parts_are_laid_out_as_a_block_is(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = amplifiers(&file, |_| vec![], cx);
    view.update(cx, |this, _| {
        this.parts.places = Places {
            own: Some(OwnLibrary::in_folder(&file.0.join("own"))),
            ..Places::nowhere()
        };
    });
    run(&view, cx, "layoutblock");
    assert!(said(&view, cx).starts_with("No blocks with a layout yet."));
    save_first_as_block(&file);
    run(&view, cx, "layoutblock");
    press(&view, cx, "block Amplifier");
    // The first has tracks already, so it comes last and is off.
    press(&view, cx, "repeathere");
    assert_eq!(part(&view, cx, "C3"), (70., 55., 0.));
    assert_eq!(counts(&view, cx), (6, 3, 3));
    all_has_caught_up(&view, cx);
    run(&view, cx, "undo");
    assert_eq!(counts(&view, cx), (2, 1, 1));
}

#[gpui::test]
fn each_set_follows_the_pointer_in_turn(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = amplifiers(&file, first, cx);
    let eye = |view: &Entity<Workspace>, cx: &VisualTestContext| {
        view.read_with(cx, |this, cx| this.board_canvas.read(cx).drawer().eye.middle())
    };
    let looked_at = eye(&view, cx);
    run(&view, cx, "replicate");
    press(&view, cx, "repeatplace");
    click(&view, cx, 25., 35.);
    assert_eq!(eye(&view, cx), looked_at);
    assert_eq!(
        (part(&view, cx, "U2"), part(&view, cx, "C2")),
        ((25., 35., 0.), (35., 40., 0.))
    );
    assert_eq!(counts(&view, cx), (4, 2, 2));
    // The second is turned on its way.
    cx.simulate_keystrokes("space");
    click(&view, cx, 60., 40.);
    let (u3, r3) = (part(&view, cx, "U3"), part(&view, cx, "R3"));
    assert_eq!((u3.0, u3.1, u3.2.abs()), (60., 40., 90.));
    assert_eq!((r3.0, (r3.1 - 40.).abs()), (60., 10.));
    assert_eq!(counts(&view, cx), (6, 3, 3));
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| assert!(this.editing.carried.is_none()));

    // Escape leaves the set in hand and all after it as they were.
    cx.simulate_keystrokes("ctrl-z ctrl-z");
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        let items = first(&this.design.board);
        this.select(Selection::of(items), false, cx);
    });
    run(&view, cx, "replicate");
    press(&view, cx, "repeatplace");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(counts(&view, cx), (2, 1, 1));
    view.read_with(cx, |this, _| assert!(!this.in_hand() && !this.has_changes()));
}

#[gpui::test]
fn a_set_with_a_locked_part_is_passed_over(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = amplifiers(&file, |board| parts(board, &["C2"]), cx);
    run(&view, cx, "lock");
    view.update(cx, |this, cx| {
        let items = first(&this.design.board);
        this.select(Selection::of(items), false, cx);
    });
    run(&view, cx, "replicate");
    press(&view, cx, "repeatplace");
    assert_eq!(said(&view, cx), "C2 is locked.");
    click(&view, cx, 60., 40.);
    assert_eq!((part(&view, cx, "U2").1, part(&view, cx, "U3").1), (50., 40.));
    assert_eq!(counts(&view, cx), (4, 2, 2));
}

#[gpui::test]
fn parts_without_a_match_are_named(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = amplifiers(&file, |board| parts(board, &["U1", "U2", "U3", "R1"]), cx);
    run(&view, cx, "replicate");
    assert_eq!(
        said(&view, cx),
        "No match for U1. It needs the same footprint and connections."
    );
}
