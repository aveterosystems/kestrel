//! Lines and shapes, texts and mounting holes drawn with their tools, an array pasted, and things selected by a lasso.

use ecad_edit::outline::ShapeTool;
use ecad_model::{Fill, ShapeKind};

use super::*;

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn shapes(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<ecad_model::Shape> {
    view.read_with(cx, |this, _| this.design.board.shapes.to_vec())
}

fn choose_shape(view: &Entity<Workspace>, cx: &mut VisualTestContext, shape: ShapeTool) {
    view.update(cx, |this, cx| this.choose_outline(cx, |c| c.shape = shape));
}

#[gpui::test]
fn circles_lines_and_outlines_are_drawn_on_the_silkscreen(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = shapes(&view, cx).len();
    run(&view, cx, "shape");
    choose_shape(&view, cx, ShapeTool::Circle);
    click(&view, cx, 120., 90.);
    click(&view, cx, 120., 90.);
    assert_eq!(said(&view, cx), "A circle needs a size above zero.");
    click(&view, cx, 122., 90.);
    let drawn = shapes(&view, cx);
    assert_eq!(drawn.len(), before + 1);
    let silk = view.read_with(cx, |this, _| this.design.board.layer("F.SilkS").unwrap());
    let circle = drawn.last().unwrap();
    assert_eq!(
        (&circle.kind, circle.layer, circle.width),
        (
            &ShapeKind::Circle {
                centre: Point::mm(120., 90.),
                radius: 2 * ecad_model::MM
            },
            silk,
            100_000
        )
    );
    // Lines go on until Enter, each a drawing of its own.
    choose_shape(&view, cx, ShapeTool::Line);
    for (x, y) in [(125., 85.), (130., 85.), (130., 90.)] {
        click(&view, cx, x, y);
    }
    press(cx, "enter");
    assert_eq!(shapes(&view, cx).len(), before + 3);
    // An outline closes at its start, filled when that is chosen.
    choose_shape(&view, cx, ShapeTool::Polygon);
    view.update(cx, |this, cx| this.choose_outline(cx, |c| c.filled = true));
    for (x, y) in [(135., 85.), (140., 85.), (140., 90.), (135., 85.)] {
        click(&view, cx, x, y);
    }
    let last = shapes(&view, cx).last().unwrap().clone();
    assert!(matches!(last.kind, ShapeKind::Polygon(_)) && last.fill == Fill::Solid);
    run(&view, cx, "undo");
    assert_eq!(shapes(&view, cx).len(), before + 3);
    run(&view, cx, "save");
    assert_eq!(file.board().shapes.len(), before + 3);
}

#[gpui::test]
fn a_text_is_typed_where_it_goes_and_changed_in_place(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = view.read_with(cx, |this, _| this.design.board.texts.len());
    run(&view, cx, "text");
    click(&view, cx, 120., 85.);
    cx.simulate_input("Rev ${REVISION}");
    press(cx, "enter");
    let text = view.read_with(cx, |this, _| {
        assert_eq!(this.design.board.texts.len(), before + 1);
        this.design.board.texts.last().unwrap().clone()
    });
    assert_eq!((&*text.text, text.at), ("Rev ${REVISION}", Point::mm(120., 85.)));
    run(&view, cx, "select");
    press(cx, "escape");
    // A double-click on it opens the same box with what it says.
    let at = spot(&view, cx, 120., 85.);
    cx.simulate_mouse_move(at, None, NONE);
    cx.simulate_click(at, NONE);
    cx.simulate_event(gpui::MouseDownEvent {
        button: LEFT,
        position: at,
        modifiers: NONE,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        button: LEFT,
        position: at,
        modifiers: NONE,
        click_count: 2,
    });
    cx.run_until_parked();
    press(cx, "cmd-a");
    cx.simulate_input("Top");
    press(cx, "enter");
    view.read_with(cx, |this, _| {
        assert_eq!(&*this.design.board.texts.last().unwrap().text, "Top")
    });
    run(&view, cx, "save");
    assert_eq!(&*file.board().texts.last().unwrap().text, "Top");
}

#[gpui::test]
fn mounting_holes_take_the_next_reference(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = view.read_with(cx, |this, _| this.design.board.footprints.len());
    run(&view, cx, "hole");
    view.update(cx, |this, cx| {
        this.choose_outline(cx, |c| c.hole_kind = ecad_edit::HoleKind::PlatedWithRing)
    });
    click(&view, cx, 105., 85.);
    click(&view, cx, 145., 85.);
    view.read_with(cx, |this, _| {
        let holes = &this.design.board.footprints[before..];
        let names: Vec<_> = holes.iter().map(|f| f.reference()).collect();
        assert_eq!(names, ["H1", "H2"]);
        assert_eq!(holes[0].pads[0].size.0, 6_400_000);
    });
    assert_eq!(said(&view, cx), "Mounting hole H2, M3.");
    // The new hole is selected; Esc lets go of it first so the hole's size can be typed.
    press(cx, "escape");
    view.read_with(cx, |this, _| {
        assert_eq!(this.selection, Selection::Nothing);
        assert_eq!(this.tool, "hole");
    });
    press(cx, "escape");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "select"));
    run(&view, cx, "save");
    assert_eq!(file.board().footprints.len(), before + 2);
}

#[gpui::test]
fn a_lasso_selects_what_it_goes_round(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let alt = Modifiers { alt: true, ..NONE };
    // Round R1, which is at 110, 100, and not as far as J1 at 130, 100.
    let way = [
        (106., 96.),
        (114., 95.),
        (116., 100.),
        (114., 105.),
        (106., 104.),
        (105., 100.),
    ];
    drag(&view, cx, &way, alt);
    view.read_with(cx, |this, _| assert!(this.outlines.is_lassoing()));
    let_go(cx);
    view.read_with(cx, |this, _| {
        assert!(!this.outlines.is_lassoing());
        let things = this.selection.things();
        assert!(things.contains(&Item::Footprint(0)), "{things:?}");
        assert!(!things.contains(&Item::Footprint(1)), "{things:?}");
    });
}

#[gpui::test]
fn an_array_is_pasted_with_new_references(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = view.read_with(cx, |this, _| this.design.board.footprints.len());
    run(&view, cx, "pastemany");
    assert_eq!(said(&view, cx), "Copy something first, then paste it as an array.");
    view.update(cx, |this, cx| {
        this.select(Selection::of([Item::Footprint(0)]), false, cx)
    });
    run(&view, cx, "copy");
    run(&view, cx, "pastemany");
    view.update_in(cx, |this, window, cx| {
        this.close_overlay(window, cx);
        this.paste_array(cx);
    });
    click(&view, cx, 110., 110.);
    view.read_with(cx, |this, _| {
        let copies = &this.design.board.footprints[before..];
        let names: Vec<_> = copies.iter().map(|f| f.reference()).collect();
        assert_eq!(names, ["R2", "R3", "R4", "R5"]);
    });
    run(&view, cx, "undo");
    view.read_with(cx, |this, _| assert_eq!(this.design.board.footprints.len(), before));
}
