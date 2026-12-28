//! The origins of the grid and of the drill files, and what follows from them.

use super::*;
use crate::grids::MeasuredFrom;

#[gpui::test]
fn a_grid_starts_where_it_is_told_to(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    cx.simulate_keystrokes("e o s");
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert_eq!(this.tool, "gridorigin"));
    click(&view, cx, 95.2, 85.1);
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.board.grid_origin, Some(Point::mm(95., 85.)));
        assert_eq!(this.tool, "select", "one click is all it takes");
        assert_eq!(this.command_title("undo"), "Undo set grid origin");
    });
    run(&view, cx, "undo");
    view.read_with(cx, |this, _| assert_eq!(this.design.board.grid_origin, None));
    run(&view, cx, "redo");

    // Typed in its window, off the grid it had.
    run(&view, cx, "gridsize");
    view.update(cx, |this, cx| {
        assert_eq!(this.set_grid_figure(Figure::GridX, "90.25", cx), Some(Ok(())));
        assert!(matches!(this.set_grid_figure(Figure::GridX, "far", cx), Some(Err(_))));
        assert_eq!(this.design.board.grid_origin, Some(Point::mm(90.25, 85.)));
        assert_eq!(this.on_grid(Point::mm(110., 100.)), Point::mm(110.25, 100.));
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    // What is dragged lands on it.
    drag(&view, cx, &[(110., 100.), (111., 100.), (113., 102.)], NONE);
    let_go(cx);
    assert_eq!(part(&view, cx, "R1"), (113.25, 102., 0.));
    run(&view, cx, "save");
    assert_eq!(file.board().grid_origin, Some(Point::mm(90.25, 85.)));
    run(&view, cx, "resetgrid");
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.board.grid_origin, None);
        assert!(this.why_not("resetgrid").is_some());
    });
}

#[gpui::test]
fn coordinates_are_measured_from_what_is_chosen(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    click(&view, cx, 110., 100.);
    let shown = |view: &Entity<Workspace>, cx: &mut VisualTestContext, from: MeasuredFrom| {
        view.update(cx, |this, cx| {
            this.settings.grids.measured_from = from;
            cx.notify();
            [Figure::X, Figure::Y].map(|figure| this.figure_of_selection(figure).unwrap().unwrap() / 1e6)
        })
    };
    assert_eq!(shown(&view, cx, MeasuredFrom::Grid), [110., 100.]);
    view.update(cx, |this, cx| {
        this.set_grid_figure(Figure::GridX, "90", cx);
        this.set_grid_figure(Figure::DrillY, "101", cx);
    });
    assert_eq!(shown(&view, cx, MeasuredFrom::Page), [110., 100.]);
    assert_eq!(shown(&view, cx, MeasuredFrom::Drill), [110., -1.]);
    assert_eq!(shown(&view, cx, MeasuredFrom::Grid), [20., 100.]);

    // What is typed is measured from there as well.
    view.update_in(cx, |this, window, cx| this.focus_figure(Figure::X, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        let state = this.editing.boxes.state(&Figure::X);
        state.update(cx, |state, cx| state.set_value("", window, cx));
    });
    cx.simulate_input("30");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(part(&view, cx, "R1"), (120., 100., 0.));
}
