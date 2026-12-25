//! Typing figures in the panel, copying, pasting and deleting.

use super::*;

#[gpui::test]
fn figures_are_typed_in_the_panel(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    click(&view, cx, 110., 100.);
    let typed = |view: &Entity<Workspace>, cx: &mut VisualTestContext, figure: Figure, words: &str, end: &str| {
        view.update_in(cx, |this, window, cx| {
            let state = this.editing.boxes.state(&figure);
            state.update(cx, |s, cx| {
                s.focus(window, cx);
                s.set_value("", window, cx);
            });
        });
        cx.run_until_parked();
        cx.simulate_input(words);
        cx.simulate_keystrokes(end);
        cx.run_until_parked();
    };
    let shown = |view: &Entity<Workspace>, cx: &VisualTestContext, figure| {
        view.read_with(cx, |this, cx| {
            this.editing.boxes.state(&figure).read(cx).value().to_string()
        })
    };
    assert_eq!(shown(&view, cx, Figure::X), "110.000");
    typed(&view, cx, Figure::X, "2.54*3 + 1in", "enter");
    assert_eq!(part(&view, cx, "R1"), (33.02, 100., 0.));
    assert_eq!(shown(&view, cx, Figure::X), "33.020");
    typed(&view, cx, Figure::Angle, "45", "enter");
    assert_eq!(part(&view, cx, "R1"), (33.02, 100., 45.));
    // One entry is one step.
    run(&view, cx, "undo");
    assert_eq!(part(&view, cx, "R1"), (33.02, 100., 0.));

    // What cannot be read changes nothing, says why, and is put back when the box is left.
    typed(&view, cx, Figure::Y, "12 apples", "enter");
    assert_eq!(part(&view, cx, "R1"), (33.02, 100., 0.));
    view.read_with(cx, |this, _| {
        assert_eq!(this.editing.boxes.wrong(&Figure::Y), Some("That is not a length."))
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(shown(&view, cx, Figure::Y), "100.000");
    assert_eq!(part(&view, cx, "R1"), (33.02, 100., 0.));

    // Two vias at once, one of which has the size already.
    view.update(cx, |this, cx| this.select(Selection::Vias(vec![0, 1]), false, cx));
    cx.run_until_parked();
    typed(&view, cx, Figure::ViaSize, "0.2", "enter");
    view.read_with(cx, |this, _| {
        assert!(this.editing.boxes.wrong(&Figure::ViaSize).is_some());
        assert_eq!(this.design.board.vias[0].size, mm(0.6));
    });
    typed(&view, cx, Figure::ViaSize, "32mil", "enter");
    view.read_with(cx, |this, _| {
        assert!(this.design.board.vias.iter().all(|v| v.size == 812_800))
    });
    run(&view, cx, "save");
    let saved = file.board();
    assert!(saved.vias.iter().all(|v| v.size == 812_800));
    assert_eq!(place(&saved, "R1"), (33.02, 100., 0.));
    // The other unit is read as well as shown.
    view.update(cx, |this, _| this.settings.unit = Unit::Mil);
    cx.run_until_parked();
    typed(&view, cx, Figure::ViaSize, "40", "enter");
    view.read_with(cx, |this, _| assert_eq!(this.design.board.vias[1].size, 1_016_000));
}

#[gpui::test]
fn things_are_copied_pasted_and_deleted(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let counts = |view: &Entity<Workspace>, cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            (this.design.board.footprints.len(), this.design.board.tracks.len())
        })
    };
    view.update(cx, |this, cx| this.select(Selection::Vias(vec![0]), false, cx));
    cx.simulate_keystrokes("ctrl-c ctrl-v");
    cx.run_until_parked();
    let at = spot(&view, cx, 140.2, 90.1);
    cx.simulate_mouse_move(at, None, NONE);
    cx.run_until_parked();
    // It is not on the board before it is placed.
    view.read_with(cx, |this, _| {
        assert!(this.editing.carried.is_some() && this.design.board.vias.len() == 2);
    });
    cx.simulate_mouse_down(at, LEFT, NONE);
    cx.simulate_mouse_up(at, LEFT, NONE);
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(this.selection, Selection::Vias(vec![2]));
        assert_eq!(this.design.board.vias[2].at, Point::new(mm(140.), mm(90.)));
        assert_eq!(this.command_title("undo"), "Undo paste");
    });
    click(&view, cx, 110., 100.);
    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    assert_eq!(counts(&view, cx), (1, 3));
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| assert_eq!(this.selection, Selection::Nothing));
    run(&view, cx, "save");
    assert_eq!((file.board().footprints.len(), file.board().vias.len()), (1, 3));
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(counts(&view, cx), (2, 3));
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| assert!(this.has_changes()));
    run(&view, cx, "save");
    assert_eq!(place(&file.board(), "R1"), (110., 100., 0.));
}
