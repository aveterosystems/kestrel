//! The title block of the board, and the texts on it that say what stands there.

use super::*;

#[gpui::test]
fn the_board_has_a_title_block_of_its_own(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    click(&view, cx, 110., 100.);
    run(&view, cx, "titleblock");
    view.read_with(cx, |this, _| assert_eq!(this.selection, Selection::Nothing));
    // Its section opens by the clock on the wall.
    std::thread::sleep(std::time::Duration::from_millis(300));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.simulate_input("Amplifier");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(&*this.design.board.title.title, "Amplifier");
        assert_eq!(this.command_title("undo"), "Undo change title block");
    });
    run(&view, cx, "save");
    assert_eq!(&*file.board().title.title, "Amplifier");
    run(&view, cx, "undo");
    view.read_with(cx, |this, _| assert_eq!(&*this.design.board.title.title, ""));
    all_has_caught_up(&view, cx);
}
