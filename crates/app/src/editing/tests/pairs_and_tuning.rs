//! Routing a pair and tuning a track with the pointer: each is laid as one step to undo, and bends are saved as a
//! tuning pattern that KiCad knows.

use super::*;

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn hover(view: &Entity<Workspace>, cx: &mut VisualTestContext, x: f64, y: f64) {
    let at = spot(view, cx, x, y);
    cx.simulate_mouse_move(at, None, NONE);
    cx.run_until_parked();
}

/// The bends on their way: how many tracks, and the amplitude the keys work from.
fn bends(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.laying().map_or(0, |laying| laying.tracks.len()))
}

#[gpui::test]
fn bends_on_a_track_are_one_step_and_saved_as_a_tuning_pattern(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    all_has_caught_up(&view, cx);
    let before = view.read_with(cx, |this, _| this.design.board.tracks.len());
    press(cx, "u r");
    view.read_with(cx, |this, _| assert!(this.tool == "tune" && this.lays_copper()));
    click(&view, cx, 114., 100.);
    assert!(
        view.read_with(cx, |this, _| this.routing.is_under_way()),
        "{}",
        said(&view, cx)
    );
    hover(&view, cx, 116., 101.5);
    let shown = bends(&view, cx);
    assert!(shown > 3, "bends follow the pointer");
    // Higher bends, by a key as in KiCad, are fewer.
    press(cx, "4");
    assert!(said(&view, cx).starts_with("Amplitude:"), "{}", said(&view, cx));
    click(&view, cx, 116., 101.5);
    all_has_caught_up(&view, cx);
    let laid = view.read_with(cx, |this, _| {
        assert!(!this.routing.is_under_way());
        assert_eq!(this.command_title("undo"), "Undo tune length");
        let board = &this.design.board;
        assert!(board.tracks.len() > before + 3);
        let group = board.groups.iter().find(|group| group.generated.is_some()).unwrap();
        assert_eq!(&*group.name, "Tuning Pattern");
        board.tracks.len()
    });
    run(&view, cx, "save");
    let saved = file.text();
    assert!(
        saved.contains("(generated") && saved.contains("(type tuning_pattern)"),
        "{saved}"
    );
    // Opened again, the bends are tracks like any other, and the pattern is kept as it was written.
    assert_eq!(file.board().tracks.len(), laid);

    press(cx, "ctrl-z");
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| assert_eq!(this.design.board.tracks.len(), before));
}

#[gpui::test]
fn escape_gives_the_bends_up_and_a_pad_is_not_tuned(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    all_has_caught_up(&view, cx);
    press(cx, "u r");
    click(&view, cx, 114., 100.);
    hover(&view, cx, 116., 101.5);
    press(cx, "escape");
    view.read_with(cx, |this, _| {
        assert!(!this.routing.is_under_way() && !this.has_changes());
    });
    click(&view, cx, 114., 97.);
    assert_eq!(said(&view, cx), "Click a track to tune its length.");
}

/// The small board, with the two nets of R1 as the halves of a pair.
pub(super) fn with_pair() -> Copy {
    let file = Copy::new();
    let text = file.text().replace("\"GND\"", "\"D_N\"").replace("\"OUT\"", "\"D_P\"");
    fs::write(file.path(), text).unwrap();
    file
}

#[gpui::test]
fn both_tracks_of_a_pair_are_laid_as_one_step(cx: &mut TestAppContext) {
    let file = with_pair();
    let (view, cx) = window(&file, cx);
    all_has_caught_up(&view, cx);
    let before = view.read_with(cx, |this, _| this.design.board.tracks.len());
    press(cx, "p i");
    view.read_with(cx, |this, _| assert!(this.tool == "pair" && this.lays_copper()));
    click(&view, cx, 109.175, 100.);
    assert!(
        view.read_with(cx, |this, _| this.routing.is_under_way()),
        "{}",
        said(&view, cx)
    );
    hover(&view, cx, 110., 104.);
    assert_eq!(bends(&view, cx) % 2, 0, "as many legs on each half");
    click(&view, cx, 110., 104.);
    press(cx, "enter");
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| {
        assert!(!this.routing.is_under_way());
        assert_eq!(this.command_title("undo"), "Undo route pair");
        let board = &this.design.board;
        let new = &board.tracks[before..];
        let nets = [board.net("D_P").unwrap(), board.net("D_N").unwrap()];
        assert!(nets.iter().all(|&net| new.iter().any(|track| track.net == net)));
    });
    press(cx, "ctrl-z");
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| assert_eq!(this.design.board.tracks.len(), before));
}

#[gpui::test]
fn starting_to_tune_leaves_the_view_where_it_is(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    all_has_caught_up(&view, cx);
    let zoom = |cx: &mut VisualTestContext| {
        view.update(cx, |this, cx| {
            let pane = this.frame.panes[1];
            let size = [pane.w as u32, pane.h as u32];
            // Long enough for any flight to arrive.
            std::thread::sleep(std::time::Duration::from_millis(800));
            this.move_view(DrawingId::Board, cx, |eye| _ = eye.next(size, 1.));
            this.board_canvas.read(cx).drawer().eye.zoom().unwrap()
        })
    };
    view.update(cx, |this, cx| {
        let at = this
            .board_canvas
            .read(cx)
            .drawer()
            .eye
            .on_canvas(Point::new(mm(114.), mm(100.)));
        this.move_view(DrawingId::Board, cx, |eye| eye.zoom_at(at, 8.));
    });
    let before = zoom(cx);
    press(cx, "u r");
    click(&view, cx, 114., 100.);
    assert!(
        view.read_with(cx, |this, _| this.routing.is_under_way()),
        "{}",
        said(&view, cx)
    );
    assert!((zoom(cx) / before - 1.).abs() < 1e-9, "the view moved to the whole net");
}
