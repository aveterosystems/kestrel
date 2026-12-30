//! Texts and text boxes on a sheet: placing them, what they say, how their letters look, and their corners.

use ecad_model::{HAlign, SchFill, SchText, ShapeKind, VAlign};

use super::*;

const LINE_BREAK: &str = "shift-enter";

fn texts(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<SchText> {
    sheet(view, cx).texts.to_vec()
}

/// The words of the text there is, its place and the size of its box, in millimetres.
fn boxed(view: &Entity<Workspace>, cx: &VisualTestContext) -> (String, (f64, f64), (f64, f64)) {
    let text = &texts(view, cx)[0];
    let (wide, high) = text.boxed.unwrap();
    // The line round it goes along.
    let b = text.at + Point::new(wide, high);
    let around = ShapeKind::Rect {
        a: text.at,
        b,
        radius: 0,
    };
    assert_eq!(sheet(view, cx).shapes[0].kind, around);
    (
        text.text.to_string(),
        millimetres(text.at),
        millimetres(Point::new(wide, high)),
    )
}

#[gpui::test]
fn a_text_box_is_drawn_typed_in_and_stretched(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    cx.update(|window, _| window.activate_window());
    see_free_space(&view, cx);
    run(&view, cx, "textbox");
    click(&view, cx, (127., 50.8));
    click(&view, cx, (128.27, 63.5));
    assert_eq!(said(&view, cx), "Too small. Click further away.");
    // The far corner can be any of the four.
    click(&view, cx, (177.8, 76.2));
    cx.simulate_input("Keep short");
    press(cx, LINE_BREAK);
    enter(cx, "and wide");
    let drawn = |words: &str| (words.to_owned(), (127., 50.8), (50.8, 25.4));
    assert_eq!(boxed(&view, cx), drawn("Keep short\nand wide"));
    assert_eq!(steps(&view, cx), 1);
    assert_eq!(selected(&view, cx), [Item::Text(0)], "one thing, not its line as well");

    press(cx, "escape escape");
    double_click(&view, cx, (150., 70.));
    // A click elsewhere keeps what was typed.
    cx.simulate_input("Two layers");
    click(&view, cx, (200., 90.));
    assert_eq!(boxed(&view, cx), drawn("Two layers"));
    // Escape does not.
    double_click(&view, cx, (150., 70.));
    cx.simulate_input("Four");
    press(cx, "escape");
    assert_eq!(boxed(&view, cx), drawn("Two layers"));
    assert_eq!(steps(&view, cx), 2);

    press(cx, "escape");
    // Opening it and Enter is no change, though the box leaves out what is round the words.
    click(&view, cx, (150., 70.));
    fill(cx, "box Text", "Two layers\\n");
    let before = steps(&view, cx);
    double_click(&view, cx, (150., 70.));
    press(cx, "enter");
    assert_eq!(
        (boxed(&view, cx).0.as_str(), steps(&view, cx)),
        ("Two layers\n", before)
    );
    run(&view, cx, "undo");
    press(cx, "escape");
    // The line stands for the whole box.
    click(&view, cx, (177.8, 63.5));
    assert_eq!(selected(&view, cx), [Item::Text(0)]);
    drag(&view, cx, &[(127., 50.8), (130., 45.), (139.7, 45.72)], NONE);
    let_go(cx);
    let stretched = ("Two layers".to_owned(), (139.7, 45.72), (38.1, 30.48));
    assert_eq!(boxed(&view, cx), stretched);
    drag(&view, cx, &[(177.8, 76.2), (150., 60.), (139.7, 60.96)], NONE);
    let_go(cx);
    assert_eq!(
        (boxed(&view, cx), said(&view, cx)),
        (stretched.clone(), "A box needs a size.".into())
    );

    run(&view, cx, "duplicate");
    click(&view, cx, (200., 90.));
    assert_eq!(said(&view, cx), "Placed the text.");
    run(&view, cx, "undo");

    run(&view, cx, "save");
    let saved = &project.saved().sheets[0].texts[0];
    assert_eq!((&*saved.text, millimetres(saved.at)), ("Two layers", (139.7, 45.72)));
    for _ in 0..3 {
        run(&view, cx, "undo");
    }
    assert!(texts(&view, cx).is_empty() && sheet(&view, cx).shapes.is_empty());
}

#[gpui::test]
fn the_letters_of_the_next_text_and_of_those_there(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    cx.update(|window, _| window.activate_window());
    see_free_space(&view, cx);
    run(&view, cx, "textbox");
    fill(cx, "box Text height", "2.5");
    click_on(cx, "letters Bold");
    click_on(cx, "Middle");
    super::shapes::choose(cx, "Fill", 2);
    click(&view, cx, (127., 50.8));
    click(&view, cx, (177.8, 76.2));
    enter(cx, "one");
    let style = |cx: &VisualTestContext, n: usize| texts(&view, cx)[n].style.clone();
    let first = style(cx, 0);
    assert_eq!((first.size, first.bold), ((mm(2.5), mm(2.5)), true));
    assert_eq!((first.h, first.v), (HAlign::Left, VAlign::Middle));
    assert_eq!(sheet(&view, cx).shapes[0].fill, SchFill::Background);

    // The one just placed is changed with the next one.
    click_on(cx, "Right");
    assert_eq!(style(cx, 0).h, HAlign::Right);
    press(cx, "escape escape");
    // A text without a box has letters of its own.
    run(&view, cx, "note");
    click(&view, cx, (190.5, 50.8));
    enter(cx, "two");
    let second = style(cx, 1);
    assert_eq!((second.size.1, second.bold, second.h), (mm(1.27), false, HAlign::Left));

    // Several at once keep what is not changed.
    press(cx, "escape escape");
    click(&view, cx, (150., 70.));
    click_with(&view, cx, (191.5, 50.3), SHIFT);
    assert_eq!(selected(&view, cx).len(), 2);
    let before = steps(&view, cx);
    click_on(cx, "letters Italic");
    assert_eq!(steps(&view, cx), before + 1);
    fill(cx, "box Text height", "0");
    assert_eq!(steps(&view, cx), before + 1, "no letters are so small");
    enter(cx, "3");
    assert_eq!(steps(&view, cx), before + 2);
    let both = [style(cx, 0), style(cx, 1)];
    assert!(both.iter().all(|style| style.italic && style.size == (mm(3.), mm(3.))));
    assert_eq!(both.map(|style| style.bold), [true, false]);
}
