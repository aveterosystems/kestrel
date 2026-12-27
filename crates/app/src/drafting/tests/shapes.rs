//! Lines and shapes on a sheet: drawing them, how they look, and their corners.

use ecad_edit::outline::ShapeTool;
use ecad_model::{LineStyle, SchFill, SchShape, ShapeKind};

use super::*;
use crate::outlines::AreaCorners;

/// The free part of the page, right of the parts, near enough to hit a corner.
fn see_free_space(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let free = ecad_model::Rect::around([Point::mm(120., 40.), Point::mm(220., 100.)]);
    view.update(cx, |this, cx| {
        this.move_view(DrawingId::Sheet, cx, |eye| eye.show(free))
    });
}

fn take(view: &Entity<Workspace>, cx: &mut VisualTestContext, shape: ShapeTool) {
    view.update(cx, |this, _| {
        this.settings.outlines.sheet_shape = shape;
        this.settings.outlines.areas = AreaCorners::Free;
    });
    run(view, cx, "sheetshape");
}

fn shapes(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<SchShape> {
    sheet(view, cx).shapes.to_vec()
}

/// The corners of lines one after the other.
fn corners(shapes: &[SchShape]) -> Vec<(f64, f64)> {
    let ends = shapes.iter().map(|shape| match shape.kind {
        ShapeKind::Line { start, end } => (millimetres(start), millimetres(end)),
        ref other => panic!("{other:?} is no line"),
    });
    let ends: Vec<_> = ends.collect();
    ends.first()
        .map(|first| first.0)
        .into_iter()
        .chain(ends.iter().map(|end| end.1))
        .collect()
}

#[gpui::test]
fn lines_are_drawn_as_one_and_their_corners_dragged(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    see_free_space(&view, cx);
    take(&view, cx, ShapeTool::Line);
    for at in [(127., 50.8), (152.4, 50.8), (152.4, 76.2)] {
        click(&view, cx, at);
    }
    press(cx, "enter");
    assert_eq!(
        corners(&shapes(&view, cx)),
        [(127., 50.8), (152.4, 50.8), (152.4, 76.2)]
    );
    assert_eq!(steps(&view, cx), 1);
    press(cx, "escape");

    // A click on one line takes the whole drawing, whose corners and middles can then be dragged.
    press(cx, "escape");
    click(&view, cx, (137.16, 50.8));
    assert_eq!(selected(&view, cx).len(), 2);
    drag(&view, cx, &[(152.4, 76.2), (160., 80.), (177.8, 88.9)], NONE);
    let_go(cx);
    assert_eq!(
        corners(&shapes(&view, cx)),
        [(127., 50.8), (152.4, 50.8), (177.8, 88.9)]
    );
    drag(&view, cx, &[(139.7, 50.8), (139., 60.), (139.7, 63.5)], NONE);
    let_go(cx);
    let bent = [(127., 50.8), (139.7, 63.5), (152.4, 50.8), (177.8, 88.9)];
    assert_eq!(corners(&shapes(&view, cx)), bent);
    assert_eq!(selected(&view, cx).len(), 3, "with the line that came");

    // Escape gives up a drag, and the menu takes a corner away.
    drag(&view, cx, &[(127., 50.8), (130., 60.), (127., 88.9)], NONE);
    press(cx, "escape");
    let_go(cx);
    assert_eq!(corners(&shapes(&view, cx)), bent);
    hover(&view, cx, (139.7, 63.5));
    right_click(&view, cx, (139.7, 63.5));
    click_on(cx, "line Remove corner");
    assert_eq!(
        corners(&shapes(&view, cx)),
        [(127., 50.8), (152.4, 50.8), (177.8, 88.9)]
    );
    assert_eq!(steps(&view, cx), 4);

    run(&view, cx, "save");
    assert_eq!(corners(&project.saved().sheets[0].shapes), corners(&shapes(&view, cx)));
    for _ in 0..4 {
        run(&view, cx, "undo");
    }
    assert!(shapes(&view, cx).is_empty());
}

#[gpui::test]
fn a_shape_looks_as_the_properties_say(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    cx.update(|window, _| window.activate_window());
    see_free_space(&view, cx);
    take(&view, cx, ShapeTool::Rectangle);
    // What is chosen before the first click is so of the next one.
    fill(cx, "box Line width", "0.5");
    click(&view, cx, (127., 50.8));
    click(&view, cx, (152.4, 76.2));
    let drawn = &shapes(&view, cx)[0];
    assert_eq!((drawn.width, drawn.fill), (mm(0.5), SchFill::None));
    let (a, b) = (Point::mm(127., 50.8), Point::mm(152.4, 76.2));
    assert_eq!(drawn.kind, ShapeKind::Rect { a, b, radius: 0 });
    press(cx, "escape");
    press(cx, "escape");

    click(&view, cx, (127., 63.5));
    assert_eq!(selected(&view, cx).len(), 1);
    fill(cx, "box Line width", "26");
    assert_eq!(shapes(&view, cx)[0].width, mm(0.5), "too wide to be a line");
    press(cx, "escape");
    choose(cx, "Line style", 1);
    assert_eq!(shapes(&view, cx)[0].style, LineStyle::Dash);
    choose(cx, "Fill", 2);
    assert_eq!(shapes(&view, cx)[0].fill, SchFill::Background);
    // With a fill the line can go.
    choose(cx, "Line style", 5);
    assert_eq!(shapes(&view, cx)[0].width, -100);
    assert_eq!(steps(&view, cx), 4);

    run(&view, cx, "save");
    let saved = &project.saved().sheets[0].shapes[0];
    assert_eq!((saved.width, saved.fill), (-100, SchFill::Background));
    for _ in 0..4 {
        run(&view, cx, "undo");
    }
    assert!(shapes(&view, cx).is_empty());
}

#[gpui::test]
fn the_colours_of_a_shape_come_from_the_picker(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    cx.update(|window, _| window.activate_window());
    see_free_space(&view, cx);
    take(&view, cx, ShapeTool::Rectangle);
    click(&view, cx, (127., 50.8));
    click(&view, cx, (152.4, 76.2));
    press(cx, "escape");
    press(cx, "escape");
    click(&view, cx, (127., 63.5));

    let red = [0xe5, 0x48, 0x4d, 255];
    click_on(cx, "Colour");
    click_on(cx, "Red");
    assert_eq!(shapes(&view, cx)[0].colour, Some(red));
    click_on(cx, "nocolour");
    assert_eq!(shapes(&view, cx)[0].colour, None, "the usual one");
    press(cx, "escape");
    // A fill of its own colour has it chosen right away.
    choose(cx, "Fill", 3);
    assert!(matches!(shapes(&view, cx)[0].fill, SchFill::Colour(_)));
    click_on(cx, "Red");
    assert_eq!(shapes(&view, cx)[0].fill, SchFill::Colour(red));
    click_on(cx, "nocolour");
    assert_eq!(shapes(&view, cx)[0].fill, SchFill::None);
}

/// Several lines are one thing to every command, not one each.
#[gpui::test]
fn a_drawing_of_several_lines_is_moved_turned_and_aligned_as_one(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    see_free_space(&view, cx);
    take(&view, cx, ShapeTool::Line);
    let bend = [(127., 50.8), (152.4, 50.8), (152.4, 76.2)];
    let other = [(177.8, 63.5), (190.5, 63.5), (190.5, 88.9)];
    for row in [bend, other] {
        row.into_iter().for_each(|at| click(&view, cx, at));
        press(cx, "enter");
    }
    press(cx, "escape escape");
    click(&view, cx, (139.7, 50.8));
    assert_eq!(view.read_with(cx, |this, _| this.selection_in_short()), "1 selected");
    // Dragged by its other line.
    drag(&view, cx, &[(152.4, 68.58), (150., 70.), (152.4, 78.74)], NONE);
    let_go(cx);
    let moved = [(127., 60.96), (152.4, 60.96), (152.4, 86.36)];
    assert_eq!(corners(&shapes(&view, cx)[..2]), moved);
    assert_eq!(selected(&view, cx).len(), 2);

    click_with(&view, cx, (184.15, 63.5), SHIFT);
    assert_eq!(selected(&view, cx).len(), 4);
    assert_eq!(view.read_with(cx, |this, _| this.selection_in_short()), "2 selected");
    run(&view, cx, "al-top");
    assert_eq!(corners(&shapes(&view, cx)[..2]), moved);
    let up = [(177.8, 60.96), (190.5, 60.96), (190.5, 86.36)];
    assert_eq!(corners(&shapes(&view, cx)[2..]), up);

    press(cx, "escape");
    click(&view, cx, (184.15, 60.96));
    for _ in 0..4 {
        run(&view, cx, "rotate");
    }
    assert_eq!(corners(&shapes(&view, cx)[2..]), up, "all the way round");
    run(&view, cx, "duplicate");
    click(&view, cx, (200., 80.));
    press(cx, "escape");
    assert_eq!(shapes(&view, cx).len(), 6);
    click(&view, cx, (139.7, 60.96));
    press(cx, "delete");
    assert_eq!(shapes(&view, cx).len(), 4);
}

/// Chooses a line of a list in the properties, counted from the first.
fn choose(cx: &mut VisualTestContext, list: &'static str, line: usize) {
    click_on(cx, list);
    press(cx, &format!("home {}enter", "down ".repeat(line)));
}
