//! Shortcuts pressed while someone types: they are about the text in the box, never about the board.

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
            this.editing.boxes.state(Figure::X).read(cx).value().to_string()
        })
    };
    // Something on the board that undo could take back.
    view.update_in(cx, |this, window, cx| {
        let state = this.editing.boxes.state(Figure::X);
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
