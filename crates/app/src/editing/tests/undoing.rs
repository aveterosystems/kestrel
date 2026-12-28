//! Nudges that become one step, and going through the steps in the history panel.

use std::time::Duration;

use super::{
    refilling::{copper, with_area},
    *,
};
use crate::layout::{Panel, arrange::HEAD};

fn steps(view: &Entity<Workspace>, cx: &VisualTestContext) -> (Vec<String>, usize) {
    view.read_with(cx, |this, _| {
        let history = this.editing.history();
        (history.labels().map(str::to_owned).collect(), history.depth())
    })
}

#[gpui::test]
fn quick_nudges_are_one_step(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    click(&view, cx, 110., 100.);
    cx.simulate_keystrokes("ctrl-right ctrl-right ctrl-down");
    cx.run_until_parked();
    assert_eq!(part(&view, cx, "R1"), (112., 101., 0.));
    assert_eq!(steps(&view, cx).0, ["Move R1"]);
    // After a pause it is another step, and so it is after something else.
    cx.executor().advance_clock(Duration::from_millis(1500));
    cx.simulate_keystrokes("ctrl-right space ctrl-right");
    cx.run_until_parked();
    assert_eq!(steps(&view, cx).0, ["Move R1", "Move R1", "Rotate R1", "Move R1"]);
    cx.simulate_keystrokes("ctrl-z ctrl-z ctrl-z");
    cx.run_until_parked();
    assert_eq!(part(&view, cx, "R1"), (112., 101., 0.));
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(part(&view, cx, "R1"), (110., 100., 0.));
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
    all_has_caught_up(&view, cx);
}

#[gpui::test]
fn quick_nudges_are_one_step_when_areas_follow_each_of_them(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    let first = copper(&view, cx);
    click(&view, cx, 130., 100.);
    for _ in 0..3 {
        cx.simulate_keystrokes("ctrl-right");
        cx.run_until_parked();
        view.read_with(cx, |this, _| assert!(!this.areas_are_old()));
    }
    assert_eq!(part(&view, cx, "J1").0, 133.);
    assert!(copper(&view, cx) != first);
    assert_eq!(steps(&view, cx), (vec!["Move J1".to_owned()], 1));
    run(&view, cx, "undo");
    assert_eq!((part(&view, cx, "J1").0, copper(&view, cx)), (130., first));
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
}

#[gpui::test]
fn a_nudge_after_saving_is_still_to_be_saved(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    click(&view, cx, 110., 100.);
    cx.simulate_keystrokes("ctrl-right ctrl-s");
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-right");
    cx.run_until_parked();
    assert_eq!((part(&view, cx, "R1").0, place(&file.board(), "R1").0), (112., 111.));
    view.read_with(cx, |this, _| assert!(this.has_changes()));
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    assert_eq!(place(&file.board(), "R1").0, 112.);
}

#[gpui::test]
fn a_click_in_the_history_goes_to_that_step(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    click(&view, cx, 110., 100.);
    cx.simulate_keystrokes("ctrl-right space delete");
    cx.run_until_parked();
    assert_eq!(
        steps(&view, cx),
        (["Move R1", "Rotate R1", "Delete R1"].map(String::from).to_vec(), 3)
    );
    run(&view, cx, "panel-history");
    cx.executor().advance_clock(Duration::from_secs(1));
    // Its slide goes by the clock of the computer, so it is ended here.
    view.update(cx, |this, cx| {
        this.sliding.moving = None;
        cx.notify();
    });
    cx.run_until_parked();
    // Its rows begin below the title, and the first is the board as it was opened.
    let row = |cx: &VisualTestContext, step: f32| {
        view.read_with(cx, |this, _| {
            let panel = this.frame.panel(Panel::History).unwrap();
            let down = HEAD + 8. + (step + 0.5) * this.row_height();
            point(px(panel.x + 60.), px(panel.y + down))
        })
    };
    let press = |cx: &mut VisualTestContext, step: f32| {
        let at = row(cx, step);
        cx.simulate_mouse_down(at, LEFT, NONE);
        cx.simulate_mouse_up(at, LEFT, NONE);
        cx.run_until_parked();
    };
    press(cx, 1.);
    assert_eq!((steps(&view, cx).1, part(&view, cx, "R1")), (1, (111., 100., 0.)));
    all_has_caught_up(&view, cx);
    press(cx, 0.);
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
    press(cx, 3.);
    view.read_with(cx, |this, _| assert_eq!(this.design.board.footprints.len(), 1));
    all_has_caught_up(&view, cx);
}
