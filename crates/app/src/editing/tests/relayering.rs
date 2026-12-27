//! More and fewer copper layers, with steps before and after.

use ecad_edit::{Command, StackEdit, add_layers};
use ecad_model::LayerId;

use super::*;
use crate::{board_setup::SetupPage, editing::relayer::ADD_LAYERS};

fn layers(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| {
        let count = this.design.board.copper().count();
        assert_eq!(this.design.facts.copper.len(), count);
        assert_eq!(this.board_shows.seen.len(), count);
        assert_eq!(this.editing.history().board().copper().count(), count);
        assert!(!this.editing.is_relayering() && !this.editing.is_behind());
        count
    })
}

/// Opens the page of the stack on a board that has one.
fn page<'a>(file: &Copy, cx: &'a mut TestAppContext) -> Window<'a> {
    let (view, cx) = window(file, cx);
    cx.simulate_resize(gpui::size(gpui::px(1480.), gpui::px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.edit(&Command::Stack(StackEdit::Start), cx);
        this.open_setup(Some(SetupPage::Stack), window, cx);
    });
    cx.run_until_parked();
    (view, cx)
}

fn press(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is on show"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn layers_are_added_and_removed_from_the_page(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = page(&file, cx);
    let before = layers(&view, cx);
    // An accepted finding is still about the same track in the file with more layers, where that has another number.
    let is_accepted = |view: &Entity<Workspace>, cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let track = this.design.board.tracks[0].src;
            let settings = this.design.check_settings();
            settings
                .exclusions
                .iter()
                .any(|e| e.items.iter().any(|item| item.src == track && track.is_some()))
        })
    };
    view.update(cx, |this, cx| {
        let dangling = ecad_edit::Violation {
            kind: "track_dangling".into(),
            at: ecad_model::Point::ZERO,
            layer: None,
            items: vec![ecad_rules::ItemId::Track(0)],
        };
        this.edit(&Command::Checks(ecad_edit::CheckEdit::Accept(vec![dangling])), cx);
    });
    assert!(is_accepted(&view, cx));
    press(cx, "Add layers");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    assert_eq!(layers(&view, cx), before + 2);
    assert!(is_accepted(&view, cx));
    view.read_with(cx, |this, _| {
        assert!(this.shows_setup(), "the page stays open");
        assert_eq!(this.command_title("undo"), "Undo add copper layers");
    });
    // The copper that is new is the next in the stack but one.
    let new = view.read_with(cx, |this, _| {
        let stack = this.design.board.stackup.iter();
        stack
            .map(|s| s.name.clone())
            .position(|name| *name == *"In1.Cu")
            .unwrap()
    });
    press(cx, Box::leak(format!("sheet {new}").into_boxed_str()));
    press(cx, "Remove layers");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    assert_eq!(layers(&view, cx), before);
    run(&view, cx, "undo");
    assert_eq!(layers(&view, cx), before + 2);
    run(&view, cx, "undo");
    assert_eq!(layers(&view, cx), before);
    run(&view, cx, "redo");
    assert_eq!(layers(&view, cx), before + 2);
}

#[gpui::test]
fn a_board_without_a_stack_takes_one_of_a_maker(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    cx.simulate_resize(gpui::size(gpui::px(1480.), gpui::px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.open_setup(Some(SetupPage::Stack), window, cx)
    });
    cx.run_until_parked();
    let before = layers(&view, cx);
    let stack = |view: &Entity<Workspace>, cx: &VisualTestContext| {
        view.read_with(cx, |this, _| this.design.board.stackup.clone())
    };
    assert!(stack(&view, cx).is_empty());
    press(cx, "standards");
    // Two layers can't be had, as a via ends on an inner one. This is the second of four.
    cx.simulate_keystrokes("down down enter");
    cx.run_until_parked();
    assert_eq!(layers(&view, cx), 4);
    let taken = stack(&view, cx);
    assert!(taken.iter().any(|sheet| sheet.thickness == 99_400), "{taken:?}");
    view.read_with(cx, |this, _| assert_eq!(this.command_title("undo"), "Undo set stackup"));
    // Taking the same again is no step.
    press(cx, "standards");
    cx.simulate_keystrokes("down down enter");
    cx.run_until_parked();
    run(&view, cx, "undo");
    assert_eq!((layers(&view, cx), stack(&view, cx).len()), (before, 0));
}

#[gpui::test]
fn steps_go_on_over_other_layers_and_each_can_be_saved(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = page(&file, cx);
    let before = layers(&view, cx);
    let turn = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.update(cx, |this, cx| this.select(Selection::Parts(vec![0]), false, cx));
        run(view, cx, "rotate");
    };
    view.update_in(cx, |this, window, cx| this.close_overlay(window, cx));
    turn(&view, cx);
    let add = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.update(cx, |this, cx| {
            let plan = add_layers(&this.design.board, LayerId(0), true).unwrap();
            this.relayer(plan, ADD_LAYERS, cx);
        });
        cx.run_until_parked();
    };
    add(&view, cx);
    turn(&view, cx);
    assert_eq!((layers(&view, cx), part(&view, cx, "R1").2), (before + 2, 180.));
    run(&view, cx, "save");
    let saved = file.board();
    assert_eq!((saved.copper().count(), place(&saved, "R1").2), (before + 2, 180.));

    // Back over all of it at once, and saved as that.
    view.update(cx, |this, cx| this.go_to_step(0, cx));
    cx.run_until_parked();
    assert_eq!((layers(&view, cx), part(&view, cx, "R1").2), (before, 0.));
    view.read_with(cx, |this, _| assert!(this.has_changes()));
    run(&view, cx, "save");
    let saved = file.board();
    assert_eq!((saved.copper().count(), place(&saved, "R1").2), (before, 0.));
    view.update(cx, |this, cx| this.go_to_step(4, cx));
    cx.run_until_parked();
    assert_eq!((layers(&view, cx), part(&view, cx, "R1").2), (before + 2, 180.));

    // Another way on from the middle has a file of its own.
    view.update(cx, |this, cx| this.go_to_step(2, cx));
    cx.run_until_parked();
    add(&view, cx);
    add(&view, cx);
    turn(&view, cx);
    assert_eq!((layers(&view, cx), part(&view, cx, "R1").2), (before + 4, 180.));
    run(&view, cx, "save");
    let saved = file.board();
    assert_eq!((saved.copper().count(), place(&saved, "R1").2), (before + 4, 180.));
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn a_change_made_meanwhile_is_kept(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = page(&file, cx);
    let before = layers(&view, cx);
    view.update(cx, |this, cx| {
        let plan = add_layers(&this.design.board, LayerId(0), true).unwrap();
        this.relayer(plan, ADD_LAYERS, cx);
        assert!(this.editing.is_relayering());
        let delete = Command::Delete {
            items: vec![Item::Footprint(0)],
        };
        this.edit(&delete, cx);
    });
    cx.run_until_parked();
    assert_eq!(layers(&view, cx), before);
    assert!(said(&view, cx).contains("changed in the meantime"));
    view.read_with(cx, |this, _| assert_eq!(this.command_title("undo"), "Undo delete"));
}

#[gpui::test]
fn the_example_keeps_its_layers(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    let before = layers(&view, cx);
    view.update(cx, |this, cx| {
        let plan = add_layers(&this.design.board, LayerId(0), true).unwrap();
        this.relayer(plan, ADD_LAYERS, cx);
    });
    cx.run_until_parked();
    assert_eq!(layers(&view, cx), before);
    assert!(said(&view, cx).contains("example project can't be changed"));
}
