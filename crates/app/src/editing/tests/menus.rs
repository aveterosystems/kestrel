//! What a right click offers on the board, and the lines beside a line of it.

use super::{refilling::with_area, *};
use crate::keys::stroke;

/// Off the board, where there is nothing.
const BESIDE: (f64, f64) = (97., 82.);

/// The small board, on which the level track at 114, 100 is free.
fn board<'a>(cx: &'a mut TestAppContext) -> (Copy, Window<'a>) {
    let file = with_area();
    fs::write(file.path(), file.text().replace("(locked yes)", "")).unwrap();
    let shown = window(&file, cx);
    (file, shown)
}

fn ask_at(view: &Entity<Workspace>, cx: &mut VisualTestContext, (x, y): (f64, f64)) {
    let at = spot(view, cx, x, y);
    cx.simulate_mouse_move(at, None, NONE);
    cx.simulate_mouse_down(at, MouseButton::Right, NONE);
    cx.simulate_mouse_up(at, MouseButton::Right, NONE);
    cx.run_until_parked();
}

/// Those of these lines that are on show, from the top.
fn shown(cx: &mut VisualTestContext, lines: &[&'static str]) -> Vec<&'static str> {
    let place = |line: &&'static str| Some((cx.debug_bounds(line)?.origin.y, *line));
    let mut shown: Vec<_> = lines.iter().filter_map(place).collect();
    shown.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    shown.into_iter().map(|(_, line)| line).collect()
}

fn point_at_line(cx: &mut VisualTestContext, line: &'static str) {
    let at = cx.debug_bounds(line).unwrap_or_else(|| panic!("no {line}")).center();
    cx.simulate_mouse_move(at, None, NONE);
    cx.run_until_parked();
}

fn choose(cx: &mut VisualTestContext, line: &'static str) {
    point_at_line(cx, line);
    let at = cx.debug_bounds(line).unwrap().center();
    cx.simulate_mouse_down(at, LEFT, NONE);
    cx.simulate_mouse_up(at, LEFT, NONE);
    cx.run_until_parked();
}

fn tool(view: &Entity<Workspace>, cx: &VisualTestContext) -> &'static str {
    view.read_with(cx, |this, _| this.tool)
}

#[gpui::test]
fn a_menu_starts_with_what_is_done_most_and_ends_with_the_properties(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = board(cx);
    let on_track = [
        "line Route from here",
        "line Drag",
        "line Break here",
        "line Select whole net",
        "line Net",
        "line Select",
        "line Arrange",
        "line Copy",
        "line Delete",
        "line Properties",
    ];
    ask_at(&view, cx, (114., 100.));
    assert_eq!(shown(cx, &on_track), on_track);
    assert!(shown(cx, &["line Board setup", "line Assembly", "line Route"]).is_empty());
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    // With nothing there it is about the board.
    let on_board = [
        "line Route",
        "line Place",
        "line Select",
        "line View",
        "line Measure",
        "line Board setup",
        "line Design rules",
    ];
    ask_at(&view, cx, BESIDE);
    assert_eq!(shown(cx, &on_board), on_board);
    assert!(shown(cx, &on_track[..3]).is_empty());
}

#[gpui::test]
fn a_part_leads_to_its_own_groups(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = board(cx);
    view.update(cx, |this, cx| {
        this.select(Selection::of([Item::Footprint(1)]), false, cx)
    });
    // Beside everything, so that the part stays selected.
    ask_at(&view, cx, BESIDE);
    let lines = [
        "line Move",
        "line Rotate",
        "line Flip to other side",
        "line Lock",
        "line Route",
        "line Part",
        "line Select",
        "line Arrange",
        "line Assembly",
        "line Datasheet",
        "line Copy",
        "line Delete",
        "line Properties",
    ];
    assert_eq!(shown(cx, &lines), lines);
    // One part alone can't be lined up with others.
    point_at_line(cx, "line Arrange");
    assert_eq!(shown(cx, &["line Group", "line Align left"]), Vec::<&str>::new());
    choose(cx, "line Assembly");
    choose(cx, "line Do not place");
    view.read_with(cx, |this, _| assert!(this.is_ticked("dnp")));
}

#[gpui::test]
fn a_track_goes_on_from_where_the_menu_was_asked_for(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = board(cx);
    ask_at(&view, cx, (114., 100.));
    choose(cx, "line Route from here");
    assert_eq!(tool(&view, cx), "route");
    view.read_with(cx, |this, _| assert!(this.routing.is_under_way()));
}

#[gpui::test]
fn a_line_opens_others_beside_it(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = board(cx);
    ask_at(&view, cx, BESIDE);
    assert!(shown(cx, &["line Differential pair"]).is_empty());
    point_at_line(cx, "line Route");
    let (route, pair) = (
        cx.debug_bounds("line Route").unwrap(),
        cx.debug_bounds("line Differential pair").unwrap(),
    );
    assert!(pair.left() > route.right() && pair.top() > route.top());

    // On the way there the pointer may cross the next line of the menu.
    let (from, to) = (route.center(), pair.center());
    let on_place = point(
        from.x + (to.x - from.x) * 0.3,
        cx.debug_bounds("line Place").unwrap().top() + px(2.),
    );
    cx.simulate_mouse_move(on_place, None, NONE);
    cx.run_until_parked();
    choose(cx, "line Differential pair");
    assert_eq!(tool(&view, cx), "pair");
    view.read_with(cx, |this, _| assert!(this.open_bar_menu().is_none()));

    // Straight down it is the next line that is meant.
    cx.simulate_keystrokes("escape");
    ask_at(&view, cx, BESIDE);
    point_at_line(cx, "line Route");
    point_at_line(cx, "line Place");
    assert_eq!(shown(cx, &["line Differential pair", "line Via"]), ["line Via"]);
}

#[gpui::test]
fn the_keyboard_goes_into_the_lines_beside_and_back(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = board(cx);
    ask_at(&view, cx, BESIDE);
    let row = |cx: &mut VisualTestContext, keys: &str| {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        !shown(cx, &["line Differential pair"]).is_empty()
    };
    assert!(!row(cx, "down"));
    assert!(row(cx, "right"));
    assert!(!row(cx, "left"));
    assert!(row(cx, "enter down"));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(tool(&view, cx), "pair");
}

/// A copper area lies under most of a board, so its menu is that of the board with the area added.
#[gpui::test]
fn the_menu_over_a_copper_area_is_that_of_the_board(cx: &mut TestAppContext) {
    let (_file, (view, cx)) = board(cx);
    view.update(cx, |this, cx| this.select(Selection::of([Item::Zone(0)]), false, cx));
    cx.simulate_keystrokes(&stroke("Shift+F10"));
    cx.run_until_parked();
    let net = view.read_with(cx, |this, _| this.design.net_name(this.design.board.zones[0].net));
    let area: &'static str = format!("line Copper area {net}").leak();
    assert_eq!(
        shown(cx, &[area, "line Board setup", "line Route"]),
        ["line Route", area, "line Board setup"]
    );
    point_at_line(cx, area);
    assert_eq!(shown(cx, &["line Refill", "line Refill all areas"]).len(), 2);
}
