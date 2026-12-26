//! Shortcuts: in a box they are about its text and never about the board, and on the board they are those of Altium.

use super::*;
use crate::{commands::Run, keys::stroke};

#[gpui::test]
fn shortcuts_in_a_box_leave_the_board_alone(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    click(&view, cx, 110., 100.);
    let press = |cx: &mut VisualTestContext, keys: &str| {
        for key in keys.split(' ') {
            cx.simulate_keystrokes(&stroke(key));
        }
        cx.run_until_parked();
    };
    let text = |cx: &VisualTestContext| {
        view.read_with(cx, |this, cx| {
            this.editing.boxes.state(&Figure::X).read(cx).value().to_string()
        })
    };
    // Something on the board that undo could take back.
    view.update_in(cx, |this, window, cx| {
        let state = this.editing.boxes.state(&Figure::X);
        state.update(cx, |s, cx| s.focus(window, cx));
    });
    cx.run_until_parked();
    press(cx, "Ctrl+A");
    cx.simulate_input("120");
    press(cx, "Enter");
    assert_eq!(part(&view, cx, "R1"), (120., 100., 0.));

    press(cx, "Ctrl+A");
    cx.simulate_input("7");
    assert_eq!(text(cx), "7");
    press(cx, "Ctrl+A Ctrl+C Ctrl+V Ctrl+V");
    assert_eq!(text(cx), "77");
    press(cx, "Ctrl+A Ctrl+X");
    assert_eq!(text(cx), "");
    // The menus of the system send the command itself.
    press(cx, "Ctrl+V");
    cx.dispatch_action(Run { id: "all" });
    cx.simulate_input("5");
    assert_eq!(text(cx), "5");
    // A key that is a command on the board, and takes a word away in a box on a Mac.
    if cfg!(target_os = "macos") {
        press(cx, "Alt+Backspace");
        assert_eq!(text(cx), "");
    }
    // More often than there is anything to take back in the box.
    for _ in 0..20 {
        press(cx, "Ctrl+Z");
    }
    press(cx, "Ctrl+C");
    view.read_with(cx, |this, _| {
        assert_eq!(this.selection, Selection::Parts(vec![0]));
        assert!(this.editing.carried.is_none());
        assert_eq!(this.design.board.footprints.len(), 2);
    });
    assert_eq!(part(&view, cx, "R1"), (120., 100., 0.));

    // The rest still work from a box.
    press(cx, "Ctrl+S");
    assert_eq!(place(&file.board(), "R1"), (120., 100., 0.));
}

#[gpui::test]
fn undo_straight_after_enter_is_about_the_board(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    click(&view, cx, 110., 100.);
    view.update_in(cx, |this, window, cx| {
        let state = this.editing.boxes.state(&Figure::X);
        state.update(cx, |s, cx| s.focus(window, cx));
    });
    cx.run_until_parked();
    let enter = |cx: &mut VisualTestContext, words: &str| {
        cx.simulate_keystrokes(&stroke("Ctrl+A"));
        cx.simulate_input(words);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    };
    // Where the part is, and what the box says.
    let now = |cx: &VisualTestContext| {
        let text = view.read_with(cx, |this, cx| {
            this.editing.boxes.state(&Figure::X).read(cx).value().to_string()
        });
        (part(&view, cx, "R1").0, text)
    };
    let step = |cx: &mut VisualTestContext, id: &'static str| {
        let key = view.read_with(cx, |this, _| this.keys.of(id)[0].clone());
        cx.simulate_keystrokes(&stroke(&key));
        cx.run_until_parked();
    };
    enter(cx, "120");
    enter(cx, "130");
    // A second Enter changes nothing, so it is still straight after the first.
    cx.simulate_keystrokes("enter");
    step(cx, "undo");
    assert_eq!(now(cx), (120., "120.000".into()));
    step(cx, "undo");
    assert_eq!(now(cx), (110., "110.000".into()));
    step(cx, "redo");
    assert_eq!(now(cx), (120., "120.000".into()));
    // From the menu of the system as well.
    cx.dispatch_action(Run { id: "undo" });
    cx.run_until_parked();
    assert_eq!(now(cx), (110., "110.000".into()));

    // Once something is typed, undo is about that.
    enter(cx, "125");
    cx.simulate_input("9");
    assert_eq!(now(cx), (125., "9".into()));
    step(cx, "undo");
    assert_eq!(now(cx), (125., "125.000".into()));
    step(cx, "undo");
    assert_eq!(now(cx).0, 125.);

    // What is typed after an undo takes the place of what that brought back.
    enter(cx, "140");
    step(cx, "undo");
    cx.simulate_input("7");
    assert_eq!(now(cx), (125., "7".into()));
}

#[gpui::test]
fn a_part_on_the_board_takes_one_reference_after_another(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    click(&view, cx, 110., 100.);
    view.update_in(cx, |this, window, cx| {
        let state = this.editing.words.state(&"Reference");
        state.update(cx, |s, cx| s.focus(window, cx));
    });
    cx.run_until_parked();
    let reference =
        |cx: &VisualTestContext| view.read_with(cx, |this, _| this.design.board.footprints[0].reference().to_owned());
    for name in ["R77", "R78"] {
        cx.simulate_keystrokes(&stroke("Ctrl+A"));
        cx.simulate_input(name);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(reference(cx), name);
    }
    // What is given up is not entered on leaving the box.
    cx.simulate_input("9");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(reference(cx), "R78");
}

#[gpui::test]
fn altiums_keys_do_what_they_do_there(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let press = |cx: &mut VisualTestContext, keys: &str| {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
    };
    // Everything on the top layer, and then nothing.
    press(cx, "s y");
    view.read_with(cx, |this, _| {
        let layer = this.design.facts.copper[0];
        let tracks = this.design.board.tracks.iter().filter(|t| t.layer == layer).count();
        let things = this.selection.things();
        let chosen = things.iter().filter(|i| matches!(i, Item::Track(_))).count();
        assert!(chosen == tracks && tracks > 0);
        assert!(!things.iter().any(|i| matches!(i, Item::Via(_) | Item::Footprint(_))));
    });
    press(cx, "x a");
    view.read_with(cx, |this, _| assert_eq!(this.selection, Selection::Nothing));

    let dim = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.board_shows.strength[4]);
    let before = dim(cx);
    press(cx, "]");
    assert!(dim(cx) > before);
    for _ in 0..30 {
        press(cx, "[");
    }
    assert_eq!(dim(cx), 0.05);

    // The place under the pointer goes to the middle, and stays under it while the view gets larger.
    let at = spot(&view, cx, 110., 100.);
    cx.simulate_mouse_move(at, None, NONE);
    press(cx, "pageup");
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    press(cx, "home");
    let now = spot(&view, cx, 110., 100.);
    let middle = view.read_with(cx, |this, _| {
        let pane = this.sliding.drawn.panes[1];
        point(px(pane.x + pane.w / 2.), px(pane.y + pane.h / 2.))
    });
    assert!(
        (now.x - middle.x).abs() < px(1.) && (now.y - middle.y).abs() < px(1.),
        "{now:?} {middle:?}"
    );

    // The grid is chosen from a menu at the pointer.
    press(cx, "g");
    press(cx, "down enter");
    view.read_with(cx, |this, _| {
        assert!(this.overlay.as_ref().is_none_or(|o| o.closing.is_some()))
    });

    // A shortcut of three keys waits for its third.
    press(cx, "t g");
    view.read_with(cx, |this, _| {
        assert_eq!(this.held.as_ref().map(|h| h.keys.as_str()), Some("T G"))
    });
    press(cx, "a");
    view.read_with(cx, |this, _| assert!(this.held.is_none()));
}
