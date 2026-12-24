//! Selecting a group by what is in it, going inside, making groups and taking them apart.

use ecad_edit::Groups;

use super::*;

const R1: Item = Item::Footprint(0);
const TRACK: Item = Item::Track(0);

fn selected(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<Item> {
    let mut things = view.read_with(cx, |this, _| this.selection.things());
    things.sort();
    things
}

/// The things in each group of the file, by the name of the group.
fn groups_in(file: &Copy) -> Vec<(String, Vec<Item>)> {
    let board = file.board();
    let groups = Groups::on(&board);
    let all = board.groups.iter();
    all.map(|g| (g.name.to_string(), groups.items(g.src.unwrap())))
        .collect()
}

#[gpui::test]
fn a_group_is_dragged_by_any_of_its_things(cx: &mut TestAppContext) {
    let file = Copy::with_group();
    let (view, cx) = window(&file, cx);
    let before = file.text();
    drag(&view, cx, &[(115., 100.), (116., 101.), (117., 104.)], NONE);
    let_go(cx);
    assert_eq!(selected(&view, cx), [TRACK, R1]);
    assert_eq!(part(&view, cx, "R1"), (112., 104., 0.));
    all_has_caught_up(&view, cx);
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    let board = file.board();
    assert_eq!(place(&board, "R1"), (112., 104., 0.));
    let start = ecad_edit::body(&board, TRACK).min.x;
    assert_eq!(start, mm(112.7));
    assert_eq!(groups_in(&file), [("Input".to_owned(), vec![TRACK, R1])]);
    cx.simulate_keystrokes("ctrl-z ctrl-s");
    cx.run_until_parked();
    assert_eq!(file.text(), before);
}

#[gpui::test]
fn a_second_click_goes_inside_and_escape_comes_out(cx: &mut TestAppContext) {
    let file = Copy::with_group();
    let (view, cx) = window(&file, cx);
    let words = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.inside_in_words());
    click(&view, cx, 110., 100.);
    assert_eq!((selected(&view, cx), words(cx)), (vec![TRACK, R1], None));
    click(&view, cx, 110., 100.);
    assert_eq!(selected(&view, cx), [R1]);
    assert_eq!(words(cx).unwrap(), "Inside Input");
    // In there, one thing moves by itself.
    drag(&view, cx, &[(115., 100.), (116., 101.), (115., 103.)], NONE);
    let_go(cx);
    assert_eq!(selected(&view, cx), [TRACK]);
    assert_eq!(part(&view, cx, "R1"), (110., 100., 0.));
    cx.simulate_keystrokes("escape");
    assert_eq!((selected(&view, cx), words(cx)), (vec![TRACK, R1], None));
    // Enter is the other way in.
    cx.simulate_keystrokes("enter");
    assert_eq!(words(cx).unwrap(), "Inside Input");
    click(&view, cx, 110., 100.);
    assert_eq!(selected(&view, cx), [R1]);
    // Whatever is outside leads out.
    click(&view, cx, 130., 100.);
    assert_eq!((selected(&view, cx), words(cx)), (vec![Item::Footprint(1)], None));
    click(&view, cx, 110., 100.);
    assert_eq!(selected(&view, cx), [TRACK, R1]);
    cx.simulate_keystrokes("escape");
    assert_eq!(selected(&view, cx), []);
}

#[gpui::test]
fn a_box_takes_a_group_when_all_of_it_is_in_there(cx: &mut TestAppContext) {
    let file = Copy::with_group();
    let (view, cx) = window(&file, cx);
    let boxes = [
        ((107., 97.), (113., 103.), vec![]),
        ((113., 103.), (107., 97.), vec![TRACK, R1]),
        ((106., 96.), (118.5, 104.), vec![TRACK, R1]),
    ];
    for (from, to, wanted) in boxes {
        drag(&view, cx, &[from, to], NONE);
        let end = spot(&view, cx, to.0, to.1);
        cx.simulate_mouse_up(end, LEFT, NONE);
        cx.run_until_parked();
        assert_eq!(selected(&view, cx), wanted);
    }
}

#[gpui::test]
fn groups_are_made_and_taken_apart(cx: &mut TestAppContext) {
    let file = Copy::with_group();
    let (view, cx) = window(&file, cx);
    let shift = Modifiers { shift: true, ..NONE };
    click(&view, cx, 110., 100.);
    view.read_with(cx, |this, _| {
        assert!(this.why_not("group").is_some() && this.why_not("ungroup").is_none());
        assert_eq!(this.group_name().unwrap(), "Input");
    });
    let at = spot(&view, cx, 130., 100.);
    cx.simulate_mouse_down(at, LEFT, shift);
    cx.simulate_mouse_up(at, LEFT, shift);
    run(&view, cx, "group");
    view.read_with(cx, |this, _| assert!(this.is_group() && this.has_changes()));
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    let all = vec![TRACK, R1, Item::Footprint(1)];
    assert_eq!(
        groups_in(&file),
        [("Input".into(), vec![TRACK, R1]), (String::new(), all)]
    );

    // J1 is locked, and so all of it stays.
    cx.simulate_keystrokes("ctrl-right");
    cx.run_until_parked();
    assert_eq!(said(&view, cx), "This group is locked.");
    assert_eq!(part(&view, cx, "R1").0, 110.);
    run(&view, cx, "ungroup");
    view.read_with(cx, |this, _| assert!(!this.is_group() && this.has_groups()));
    run(&view, cx, "ungroup");
    view.read_with(cx, |this, _| assert!(this.why_not("ungroup").is_some()));
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    assert_eq!(groups_in(&file), []);
}

#[gpui::test]
fn a_group_is_copied_and_deleted_as_one(cx: &mut TestAppContext) {
    let file = Copy::with_group();
    let (view, cx) = window(&file, cx);
    click(&view, cx, 115., 100.);
    cx.simulate_keystrokes("ctrl-c ctrl-v enter");
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(this.is_group());
        assert_eq!((this.selection.len(), this.design.board.groups.len()), (2, 2));
    });
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    let sizes: Vec<usize> = groups_in(&file).iter().map(|g| g.1.len()).collect();
    assert_eq!(sizes, [2, 2]);
    cx.simulate_keystrokes("delete ctrl-s");
    cx.run_until_parked();
    assert_eq!(groups_in(&file), [("Input".to_owned(), vec![TRACK, R1])]);
}
