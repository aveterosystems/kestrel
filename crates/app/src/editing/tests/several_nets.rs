//! Routing several nets together with the pointer: a box over their pads or clicks on them, and one step to undo.

use super::*;

/// The small board with two rows of four pads that face each other: U1 at x 104 and U2 at x 116, 1 mm apart from y 84
/// on. They share the nets A0 to A3.
pub(super) fn with_rows() -> Copy {
    let file = Copy::new();
    let row = |part: usize, x: i32| {
        let pad = |i: usize| {
            format!(
                "(pad \"{0}\" smd rect (at 0 {i}) (size 1.2 0.5) (layers \"F.Cu\" \"F.Mask\") (net \"A{i}\")
                (uuid \"30000000-0000-4000-8000-0000000000{part}{0}\"))",
                i + 1
            )
        };
        let pads: String = (0..4).map(pad).collect();
        format!(
            "(footprint \"Test:Row\" (layer \"F.Cu\") (uuid \"30000000-0000-4000-8000-000000000{part}00\") (at {x} 84)
            (property \"Reference\" \"U{part}\" (at 0 -2 0) (layer \"F.SilkS\")
            (uuid \"30000000-0000-4000-8000-000000000{part}01\")) (attr smd) {pads})\n"
        )
    };
    let text = file
        .text()
        .replacen("\t(footprint", &(row(1, 104) + &row(2, 116) + "\t(footprint"), 1);
    fs::write(file.path(), text).unwrap();
    file
}

pub(super) fn ready<'a>(file: &Copy, cx: &'a mut TestAppContext) -> Window<'a> {
    let (view, cx) = window(file, cx);
    all_has_caught_up(&view, cx);
    run(&view, cx, "multi");
    view.read_with(cx, |this, _| assert!(this.tool == "multi" && this.lays_copper()));
    (view, cx)
}

/// Draws a box over U1 and lets go beside it.
pub(super) fn box_over_first(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    drag(view, cx, &[(102.5, 83.), (105., 86.), (106., 88.)], NONE);
    let_go(cx);
}

fn hover(view: &Entity<Workspace>, cx: &mut VisualTestContext, x: f64, y: f64) {
    let at = spot(view, cx, x, y);
    cx.simulate_mouse_move(at, None, NONE);
    cx.run_until_parked();
}

fn missing(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.connections.as_ref().unwrap().missing)
}

fn is_under_way(view: &Entity<Workspace>, cx: &VisualTestContext) -> bool {
    view.read_with(cx, |this, _| this.routing.is_under_way())
}

#[gpui::test]
fn a_box_over_pads_starts_and_all_tracks_are_one_step(cx: &mut TestAppContext) {
    let file = with_rows();
    let (view, cx) = ready(&file, cx);
    let (before, open) = (
        view.read_with(cx, |this, _| this.design.board.tracks.len()),
        missing(&view, cx),
    );
    box_over_first(&view, cx);
    assert!(is_under_way(&view, cx), "{}", said(&view, cx));
    view.read_with(cx, |this, _| assert_eq!(this.lit_nets().len(), 4));
    hover(&view, cx, 110., 85.5);
    click(&view, cx, 110., 85.5);
    // Between two pads, further from both than a click reaches.
    click(&view, cx, 116., 85.5);
    all_has_caught_up(&view, cx);
    assert!(
        !is_under_way(&view, cx),
        "arriving on the pads ends it: {}",
        said(&view, cx)
    );
    view.read_with(cx, |this, _| assert!(this.lit_nets().is_empty()));
    assert_eq!(missing(&view, cx), open - 4);
    view.read_with(cx, |this, _| {
        assert_eq!(this.command_title("undo"), "Undo route nets together");
        assert_eq!(this.tool, "multi", "the tool stays in hand");
    });
    run(&view, cx, "save");
    let laid = view.read_with(cx, |this, _| this.design.board.tracks.len());
    assert_eq!(file.board().tracks.len(), laid);
    click(&view, cx, 104., 84.);
    view.read_with(cx, |this, _| assert_eq!(this.picked_pads().count(), 1));
    run(&view, cx, "undo");
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.board.tracks.len(), before);
        assert_eq!(
            this.picked_pads().count(),
            0,
            "what was picked is of the board from before"
        );
    });
}

#[gpui::test]
fn pads_are_picked_and_put_back_by_clicks(cx: &mut TestAppContext) {
    let file = with_rows();
    let (view, cx) = ready(&file, cx);
    let picked = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.picked_pads().count());
    click(&view, cx, 107., 92.);
    assert_eq!(said(&view, cx), "Click a pad, or drag a box over several.");
    for y in [84., 85., 86.] {
        click(&view, cx, 104., y);
    }
    assert_eq!(picked(cx), 3);
    click(&view, cx, 104., 85.);
    assert_eq!(picked(cx), 2);
    // The other pad of a net takes the place of the first.
    click(&view, cx, 116., 86.);
    assert_eq!(picked(cx), 2);
    click(&view, cx, 104., 86.);
    click(&view, cx, 104., 85.);
    click(&view, cx, 108., 85.);
    assert!(is_under_way(&view, cx), "{}", said(&view, cx));
    assert_eq!(
        (picked(cx), view.read_with(cx, |this, _| this.nets_together().len())),
        (0, 3)
    );
}

#[gpui::test]
fn escape_puts_the_picked_pads_back_before_the_tool(cx: &mut TestAppContext) {
    let file = with_rows();
    let (view, cx) = ready(&file, cx);
    click(&view, cx, 104., 84.);
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |this, _| {
        assert_eq!((this.picked_pads().count(), this.tool), (0, "multi"))
    });
    click(&view, cx, 104., 84.);
    run(&view, cx, "route");
    view.read_with(cx, |this, _| {
        assert_eq!(this.picked_pads().count(), 0, "another tool drops them")
    });
    run(&view, cx, "multi");
    box_over_first(&view, cx);
    hover(&view, cx, 110., 85.5);
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |this, _| {
        assert!(!this.routing.is_under_way() && !this.has_changes())
    });
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "select"));
}

#[gpui::test]
fn keys_change_the_gap_within_the_rules(cx: &mut TestAppContext) {
    let file = with_rows();
    let (view, cx) = ready(&file, cx);
    view.update(cx, |this, _| this.set_grid_for_test(100_000));
    let why = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.why_not_route("gapmore").is_some());
    assert!(why(cx), "only while nets are on their way");
    box_over_first(&view, cx);
    hover(&view, cx, 110., 92.);
    let gap = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.laying_figure(Figure::NextGap).unwrap());
    let least = gap(cx);
    cx.simulate_keystrokes("shift-b");
    let wider = gap(cx);
    assert!(wider > least);
    cx.simulate_keystrokes("shift-b");
    assert!((gap(cx) - wider - (wider - least)).abs() < 1e-6);
    cx.simulate_keystrokes("b");
    assert_eq!(gap(cx), wider);
    cx.simulate_keystrokes("c");
    assert_eq!(gap(cx), least);
    cx.simulate_keystrokes("b");
    assert_eq!(gap(cx), least, "never closer than the rules allow");
    assert!(
        said(&view, cx).ends_with("the least the rules allow."),
        "{}",
        said(&view, cx)
    );
}
