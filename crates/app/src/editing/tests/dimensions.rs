//! Dimensions placed by clicks, changed in the panel and by their grips, undone and saved.

use ecad_model::{Dimension, DimensionKind, TextPlace, UnitShown};

use super::*;
use crate::{dimensions::Kind, keys::stroke};

/// Those that the window has besides the one in the file.
fn new_ones(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<Dimension> {
    view.read_with(cx, |this, _| {
        this.design.board.dimensions.values().skip(1).cloned().collect()
    })
}

fn only(view: &Entity<Workspace>, cx: &VisualTestContext) -> Dimension {
    let mut all = new_ones(view, cx);
    assert_eq!(all.len(), 1);
    all.remove(0)
}

fn says(dimension: &Dimension) -> &str {
    dimension.text.as_ref().map_or("", |text| &text.text)
}

fn take(view: &Entity<Workspace>, cx: &mut VisualTestContext, kind: Kind) {
    run(view, cx, "dim");
    view.update(cx, |this, cx| this.choose_outline(cx, |c| c.dimension.kind = kind));
}

fn words(view: &Entity<Workspace>, cx: &mut VisualTestContext, key: &'static str, words: &str) {
    view.update_in(cx, |this, window, cx| this.editing.words.focus(&key, window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes(&stroke("Ctrl+A"));
    match words {
        "" => cx.simulate_keystrokes("backspace"),
        words => cx.simulate_input(words),
    }
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

fn figure(view: &Entity<Workspace>, cx: &mut VisualTestContext, figure: Figure, words: &str) {
    view.update_in(cx, |this, window, cx| this.focus_figure(figure, window, cx));
    cx.run_until_parked();
    cx.simulate_input(words);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

/// The distance between the pads of R1, which are not on the grid.
fn across_r1(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    take(view, cx, Kind::Linear);
    click(view, cx, 109.2, 100.);
    click(view, cx, 110.8, 100.);
    click(view, cx, 110., 94.);
}

#[gpui::test]
fn a_linear_one_measures_from_pad_to_pad_and_is_saved(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    across_r1(&view, cx);
    let new = only(&view, cx);
    assert_eq!(
        (new.start, new.end),
        (Point::mm(109.175, 100.), Point::mm(110.825, 100.))
    );
    assert_eq!(
        (new.kind, new.height),
        (DimensionKind::Orthogonal { is_upright: false }, mm(-6.))
    );
    assert_eq!(says(&new), "1.65 mm");
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.layer_name(new.layer), "Dwgs.User");
        assert!(this.board_shows.extras.contains("notes"), "what was drawn has to show");
        assert_eq!(this.selection_in_short(), "Dimension");
        assert_eq!(this.command_title("undo"), "Undo add dimension");
    });
    run(&view, cx, "undo");
    assert!(new_ones(&view, cx).is_empty());
    run(&view, cx, "redo");
    run(&view, cx, "save");
    let saved = file.board();
    assert_eq!(saved.dimensions.len(), 2);
    let saved = saved.dimensions.values().find(|d| d.start == new.start).unwrap();
    assert_eq!((says(saved), saved.height, saved.end), ("1.65 mm", new.height, new.end));
}

#[gpui::test]
fn every_kind_is_made_by_its_clicks(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    // The next kind comes by the same key as the next shape.
    run(&view, cx, "dim");
    view.update(cx, |this, cx| assert!(this.outline_key("Shift+Space", cx)));
    assert_eq!(said(&view, cx), "Aligned.");
    let mut last = |kind, clicks: &[(f64, f64)]| {
        let before = new_ones(&view, cx).len();
        take(&view, cx, kind);
        for (n, (x, y)) in clicks.iter().enumerate() {
            let note = view.read_with(cx, |this, _| this.outline_note());
            assert_eq!(note, Some(kind.note(n)));
            click(&view, cx, *x, *y);
        }
        if kind == Kind::Leader {
            cx.simulate_input("Pin 1");
            cx.simulate_keystrokes("enter");
            cx.run_until_parked();
        }
        let all = new_ones(&view, cx);
        assert_eq!(all.len(), before + 1, "{kind:?}");
        all.last().unwrap().clone()
    };
    let aligned = last(Kind::Aligned, &[(113., 113.), (116., 117.), (112., 118.)]);
    assert_eq!((says(&aligned), aligned.kind), ("5.00 mm", DimensionKind::Aligned));
    // The round pad of J1 is 1.7 wide, and the click that is only near its edge lands on it.
    let radius = last(Kind::Radius, &[(130., 100.), (131., 100.)]);
    assert_eq!((says(&radius), radius.end), ("R 0.85 mm", Point::mm(130.85, 100.)));
    let leader = last(Kind::Leader, &[(130., 100.), (134., 104.)]);
    assert_eq!((says(&leader), leader.start), ("Pin 1", Point::mm(130., 100.)));
    let centre = last(Kind::Centre, &[(110., 115.), (112., 115.)]);
    assert_eq!((centre.text, centre.end), (None, Point::mm(112., 115.)));
}

#[gpui::test]
fn clicks_are_taken_back_and_nothing_is_measured_from_a_place_to_itself(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    take(&view, cx, Kind::Aligned);
    let clicks = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.outlines.points().len());
    click(&view, cx, 113., 113.);
    click(&view, cx, 113., 113.);
    assert_eq!(clicks(cx), 1);
    click(&view, cx, 116., 117.);
    assert_eq!(clicks(cx), 2);
    cx.simulate_keystrokes("backspace");
    assert_eq!(clicks(cx), 1);
    cx.simulate_keystrokes("escape");
    assert_eq!(clicks(cx), 0);
    // An empty leader is none.
    take(&view, cx, Kind::Leader);
    click(&view, cx, 130., 100.);
    click(&view, cx, 134., 104.);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(new_ones(&view, cx).is_empty());
}

#[gpui::test]
fn the_panel_changes_the_one_that_is_selected(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    across_r1(&view, cx);
    words(&view, cx, "prefix", "about ");
    assert_eq!(says(&only(&view, cx)), "about 1.65 mm", "with the space that was typed");
    words(&view, cx, "said", "two");
    assert_eq!(says(&only(&view, cx)), "about two mm");
    words(&view, cx, "said", "");
    figure(&view, cx, Figure::ArrowLength, "0.8");
    figure(&view, cx, Figure::TextHeight, "1.5");
    let new = only(&view, cx);
    assert_eq!((says(&new), new.style.arrow), ("about 1.65 mm", mm(0.8)));
    assert_eq!(new.text.as_ref().unwrap().style.size, (mm(1.5), mm(1.5)));
    figure(&view, cx, Figure::ArrowLength, "0");
    view.read_with(cx, |this, _| {
        let wrong = this.editing.boxes.wrong(&Figure::ArrowLength);
        assert_eq!(wrong, Some("Arrow length must be greater than 0."));
    });
    assert_eq!(only(&view, cx), new);

    // On the line the crossbar has one piece more, which is selected as well, also after undo and redo.
    view.update(cx, |this, cx| {
        this.change_shown(|d| d.text_place = TextPlace::Inline, cx)
    });
    let is_whole = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let number = *this.design.board.dimensions.keys().last().unwrap();
            let lines = this
                .design
                .board
                .shapes
                .iter()
                .filter(|s| s.src == Some(number))
                .count();
            this.selection.len() == lines + 1
        })
    };
    assert!(is_whole(cx));
    run(&view, cx, "undo");
    assert!(is_whole(cx));
    run(&view, cx, "redo");
    assert!(is_whole(cx));
}

#[gpui::test]
fn what_is_chosen_for_the_next_one_holds_for_it(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    run(&view, cx, "dim");
    view.update(cx, |this, cx| {
        this.change_shown(
            |next| (next.value.precision, next.value.unit_shown) = (3, UnitShown::InBrackets),
            cx,
        )
    });
    figure(&view, cx, Figure::ArrowLength, "0.6");
    // The unit is that of the window until another one is chosen.
    view.update(cx, |this, _| this.settings.unit = crate::settings::Unit::Mil);
    across_r1(&view, cx);
    assert_eq!(says(&only(&view, cx)), "64.961 (mils)");
    run(&view, cx, "undo");
    view.update(cx, |this, _| this.settings.unit = crate::settings::Unit::Mm);
    across_r1(&view, cx);
    let new = only(&view, cx);
    assert_eq!((says(&new), new.style.arrow), ("1.650 (mm)", mm(0.6)));
    // Its layer starts hidden, unless there is a dimension on it.
    let starts_with = view.read_with(cx, |this, _| {
        crate::drawings::shows::BoardShows::new(&this.design).extras
    });
    assert!(starts_with.contains("notes"));
    let saved = view.read_with(cx, |this, _| serde_json::to_string(&this.settings.outlines).unwrap());
    let read: crate::outlines::OutlineChoices = serde_json::from_str(&saved).unwrap();
    view.read_with(cx, |this, _| assert_eq!(read, this.settings.outlines));
}

#[gpui::test]
fn a_click_takes_all_of_it_and_a_grip_changes_it(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    across_r1(&view, cx);
    run(&view, cx, "select");
    click(&view, cx, 135., 115.);
    // On the line up from the left pad.
    click(&view, cx, 109.175, 97.);
    let selected = view.read_with(cx, |this, _| {
        let things = this.selection.things();
        assert!(this.dimension_of(&things).is_some());
        things.len()
    });
    assert!(selected > 4);
    // The right end goes to the via, whose middle it lands on. It goes on measuring across.
    drag(&view, cx, &[(110.825, 100.), (115., 105.), (120.9, 109.9)], NONE);
    let is_boxed = view.read_with(cx, |this, cx| this.drag_box(DrawingId::Board, cx).is_some());
    assert!(!is_boxed, "a drag of a grip draws no box to select with");
    let_go(cx);
    let new = only(&view, cx);
    assert_eq!((new.end, says(&new)), (Point::mm(121., 110.), "11.82 mm"));
    view.read_with(cx, |this, _| {
        assert_eq!(this.command_title("undo"), "Undo change dimension");
        assert!(this.dimension_of(&this.selection.things()).is_some());
    });
    // Pressed between the grips, all of it moves, and its start lands on the grid.
    drag(&view, cx, &[(109.175, 97.), (111., 97.), (112.175, 97.)], NONE);
    let_go(cx);
    let moved = only(&view, cx);
    assert_eq!((moved.start.x, says(&moved)), (mm(112.), "11.82 mm"));
    run(&view, cx, "copy");
    assert_eq!(said(&view, cx), "Copied one item.");
    run(&view, cx, "lock");
    assert_eq!(said(&view, cx), "This dimension is locked.");
    run(&view, cx, "delete");
    assert_eq!(said(&view, cx), "This dimension is locked.");
    run(&view, cx, "lock");
    run(&view, cx, "delete");
    assert_eq!(said(&view, cx), "Deleted.");
    assert!(new_ones(&view, cx).is_empty());
}

#[gpui::test]
fn a_double_click_on_the_measure_asks_for_other_words(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    across_r1(&view, cx);
    run(&view, cx, "select");
    let text = only(&view, cx).text.unwrap().at;
    let twice = |cx: &mut VisualTestContext| {
        let at = spot(&view, cx, text.x as f64 / 1e6, text.y as f64 / 1e6);
        cx.simulate_mouse_move(at, None, NONE);
        cx.simulate_event(gpui::MouseDownEvent {
            position: at,
            button: LEFT,
            modifiers: NONE,
            click_count: 2,
            first_mouse: false,
        });
        cx.run_until_parked();
    };
    twice(cx);
    // Nothing else was typed, so it goes on measuring.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(only(&view, cx).value.said, None);
    twice(cx);
    cx.simulate_input("2");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(says(&only(&view, cx)), "2 mm");
}
