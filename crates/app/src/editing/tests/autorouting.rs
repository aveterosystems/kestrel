//! Whole nets routed at once, chosen in the popover and laid as one step to undo, and unrouted the same way.

use ecad_edit::{Command, New};
use ecad_model::{NetId, Track, mm};

use super::{copper_jobs::press, refilling::nudge, *};

fn missing(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.connections.as_ref().unwrap().missing)
}

fn tracks(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.design.board.tracks.len())
}

#[gpui::test]
fn open_nets_are_routed_as_one_step(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let (before, open) = (tracks(&view, cx), missing(&view, cx));
    assert!(open > 0);
    run(&view, cx, "auto");
    press(cx, "autoroutenow");
    cx.run_until_parked();
    let said = said(&view, cx);
    assert!(said.starts_with("Routed "), "{said}");
    assert!(missing(&view, cx) < open && tracks(&view, cx) > before);
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| assert_eq!(this.selection, Selection::Nothing));
    run(&view, cx, "undo");
    assert_eq!((tracks(&view, cx), missing(&view, cx)), (before, open));
}

#[gpui::test]
fn stopping_leaves_the_board_as_it_was(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = tracks(&view, cx);
    view.update(cx, |this, cx| {
        this.autoroute(cx);
        let why = this.why_not_act();
        assert_eq!(
            why.as_deref(),
            Some("Already routing nets. Click the status bar to stop.")
        );
        this.stop_action(cx);
        assert_eq!(this.why_not_act(), None);
    });
    cx.run_until_parked();
    assert_eq!(tracks(&view, cx), before);
    assert_eq!(said(&view, cx), "Stopped. Nothing was changed.");
}

#[gpui::test]
fn the_board_is_watched_while_it_is_routed(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = tracks(&view, cx);
    let bare = |this: &Workspace| {
        let mut board = this.design.board.clone();
        board.tracks = Default::default();
        this.snapshot().with(board)
    };
    view.update_in(cx, |this, window, cx| {
        this.action_moved(bare(this), cx);
        assert!(this.watched().unwrap().design.board.tracks.is_empty() && !this.can_edit());
        assert!(this.why_locked().unwrap().contains("Click the status bar to stop"));
        // An undo only takes the user back to their own board, and they are left there.
        this.run("undo", window, cx);
        this.action_moved(bare(this), cx);
        assert!(this.watched().is_none() && this.can_edit());
        assert!(this.end_action(cx).is_none());
        this.action_moved(bare(this), cx);
        assert!(this.end_action(cx).is_some() && this.watched().is_none());
        // The assistant's draft goes before it.
        this.draft_moved(Some(this.snapshot()), cx);
        this.action_moved(bare(this), cx);
        assert_eq!(this.watched().unwrap().design.board.tracks.len(), before);
        assert!(this.end_action(cx).is_none() && this.watched().is_some());
    });
    assert_eq!(tracks(&view, cx), before);
}

#[gpui::test]
fn nothing_is_laid_on_a_board_that_changed_meanwhile(cx: &mut TestAppContext) {
    let file = super::refilling::with_area();
    let (view, cx) = window(&file, cx);
    let before = tracks(&view, cx);
    view.update(cx, |this, cx| this.autoroute(cx));
    nudge(&view, cx);
    cx.run_until_parked();
    assert_eq!(tracks(&view, cx), before);
    assert_eq!(said(&view, cx), "The board changed in the meantime. Try again.");
}

#[gpui::test]
fn the_selected_nets_are_unrouted_as_one_step_and_locked_tracks_stay(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let of = |net: NetId, view: &Entity<Workspace>, cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let tracks = this.design.board.tracks.iter();
            tracks.filter(|track| track.net == net && !track.locked).count()
        })
    };
    let net = view.read_with(cx, |this, _| this.design.board.tracks[0].net);
    view.update(cx, |this, cx| {
        let other = NetId(if net == NetId(1) { 2 } else { 1 });
        let track = this.design.board.tracks[0];
        this.edit(&Command::Add(vec![New::Track(Track { net: other, ..track })]), cx);
    });
    let (before, on_net) = (tracks(&view, cx), of(net, &view, cx));
    assert!(on_net < before);
    view.update(cx, |this, cx| this.select(Selection::Net(net), false, cx));
    run(&view, cx, "unroute");
    press(cx, "unroutenow");
    assert!(said(&view, cx).starts_with("Removed "), "{}", said(&view, cx));
    assert_eq!((of(net, &view, cx), tracks(&view, cx)), (0, before - on_net));
    run(&view, cx, "undo");
    assert_eq!(tracks(&view, cx), before);

    // With nothing selected it is for all.
    view.update(cx, |this, cx| this.select(Selection::Nothing, false, cx));
    run(&view, cx, "unroute");
    press(cx, "unroutenow");
    let left = view.read_with(cx, |this, _| this.design.board.tracks.clone());
    assert!(!left.is_empty() && left.iter().all(|track| track.locked), "{left:?}");
}

#[gpui::test]
fn the_time_limit_is_typed_in_the_popover(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, _| {
        assert_eq!(this.autorouting.minutes, 5.);
        assert!(this.set_route_minutes("0.1").is_err() && this.set_route_minutes("soon").is_err());
        assert_eq!(this.autorouting.minutes, 5.);
        this.set_route_minutes("12").unwrap();
        assert_eq!(this.autorouting.minutes, 12.);
    });
}

#[gpui::test]
fn how_supplies_are_routed_is_chosen_in_the_popover(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, _| {
        assert_eq!(
            (this.autorouting.supply_width, this.autorouting.path_areas),
            (mm(0.5), None)
        );
        assert!(this.set_supply_width("5.1").is_err() && this.set_supply_width("wide").is_err());
        this.set_supply_width("0.8").unwrap();
        assert_eq!(this.autorouting.supply_width, mm(0.8));
        this.set_supply_width("0").unwrap();
        assert_eq!(this.autorouting.supply_width, 0);
    });
    run(&view, cx, "auto");
    press(cx, "autopath");
    let first = view.read_with(cx, |this, _| this.autorouting.path_areas.unwrap());
    press(cx, "autopath");
    view.read_with(cx, |this, _| assert_eq!(this.autorouting.path_areas, Some(!first)));
}
