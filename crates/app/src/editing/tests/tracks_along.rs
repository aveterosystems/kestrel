//! Parts that take their tracks along.

use ecad_model::TrackShape;

use super::*;

/// The ends of the tracks, in millimetres.
fn lines(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<[f64; 4]> {
    let of = |n: i64| n as f64 / 1e6;
    view.read_with(cx, |this, _| {
        let tracks = this.design.board.tracks.iter();
        let line = |track: &ecad_model::Track| match track.shape {
            TrackShape::Line { start, end } => Some([start.x, start.y, end.x, end.y].map(of)),
            TrackShape::Arc(_) => None,
        };
        tracks.filter_map(line).collect()
    })
}

/// Whether a track ends on the pad of R1 with a track, for where R1 is now.
fn is_joined(view: &Entity<Workspace>, cx: &VisualTestContext) -> bool {
    let (x, y, _) = part(view, cx, "R1");
    let pad = [x + 0.825, y];
    lines(view, cx).iter().any(|l| l[..2] == pad || l[2..] == pad)
}

fn missing(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.connections.as_ref().unwrap().missing)
}

#[gpui::test]
fn a_part_takes_its_track_along_as_one_step(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let (before, open) = (lines(&view, cx), missing(&view, cx));
    drag(&view, cx, &[(110., 100.), (111., 102.), (112., 105.)], NONE);
    view.read_with(cx, |this, _| {
        // The new tracks are only drawn.
        assert!(!this.has_changes());
        assert!(!this.laying().unwrap().tracks.is_empty());
        assert_eq!(this.selection, Selection::Parts(vec![0]));
    });
    assert_eq!(missing(&view, cx), open);
    let_go(cx);
    all_has_caught_up(&view, cx);
    assert!(is_joined(&view, cx), "{:?}", lines(&view, cx));
    assert_eq!((part(&view, cx, "R1"), missing(&view, cx)), ((112., 105., 0.), open));
    view.read_with(cx, |this, _| assert_eq!(this.selection, Selection::Parts(vec![0])));
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    all_has_caught_up(&view, cx);
    assert_eq!((part(&view, cx, "R1"), lines(&view, cx)), ((110., 100., 0.), before));
    view.read_with(cx, |this, _| assert_eq!(this.selection, Selection::Parts(vec![0])));
    cx.simulate_keystrokes("ctrl-y");
    cx.run_until_parked();
    assert!(is_joined(&view, cx));
}

#[gpui::test]
fn a_part_turned_on_the_way_keeps_its_track(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let open = missing(&view, cx);
    drag(&view, cx, &[(110., 100.), (111., 102.), (112., 105.)], NONE);
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    let_go(cx);
    all_has_caught_up(&view, cx);
    assert_eq!((part(&view, cx, "R1"), missing(&view, cx)), ((112., 105., 90.), open));
}

#[gpui::test]
fn a_key_leaves_the_tracks_and_takes_them_again(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = lines(&view, cx);
    drag(&view, cx, &[(110., 100.), (111., 102.), (112., 105.)], NONE);
    cx.simulate_keystrokes("space");
    cx.simulate_keystrokes("shift-r");
    cx.run_until_parked();
    assert_eq!(said(&view, cx), "Tracks stay when parts move.");
    view.read_with(cx, |this, _| {
        assert!(this.laying().is_none() && this.settings.routing.leave_tracks)
    });
    let_go(cx);
    all_has_caught_up(&view, cx);
    assert_eq!((part(&view, cx, "R1"), lines(&view, cx)), ((112., 105., 90.), before));
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();

    drag(&view, cx, &[(110., 100.), (111., 102.), (112., 105.)], NONE);
    cx.simulate_keystrokes("shift-r");
    cx.run_until_parked();
    let_go(cx);
    all_has_caught_up(&view, cx);
    assert!(is_joined(&view, cx));
}

#[gpui::test]
fn a_part_that_goes_back_leaves_its_tracks_as_they_were(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = lines(&view, cx);
    drag(&view, cx, &[(110., 100.), (111., 102.), (112., 105.)], NONE);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let_go(cx);
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| assert!(this.laying().is_none() && !this.has_changes()));
    assert_eq!(lines(&view, cx), before);
}

#[gpui::test]
fn the_drag_command_takes_tracks_whatever_is_chosen(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, _| this.settings.routing.leave_tracks = true);
    let at = spot(&view, cx, 110., 100.);
    cx.simulate_mouse_move(at, None, NONE);
    cx.simulate_keystrokes("m d");
    cx.run_until_parked();
    let to = spot(&view, cx, 112., 105.);
    cx.simulate_mouse_move(to, None, NONE);
    cx.run_until_parked();
    click(&view, cx, 112., 105.);
    all_has_caught_up(&view, cx);
    assert_eq!(part(&view, cx, "R1"), (112., 105., 0.));
    assert!(is_joined(&view, cx));
    view.read_with(cx, |this, _| assert!(this.settings.routing.leave_tracks));
}

#[gpui::test]
fn a_part_let_go_before_the_board_is_ready_lands_with_its_tracks(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let place = |x: f64, y: f64| Point::new(mm(x), mm(y));
    view.update(cx, |this, cx| {
        this.select(Selection::Parts(vec![0]), false, cx);
        this.carry_with_tracks(Item::Footprint(0), cx);
        this.carry_to(place(110., 100.), NONE, cx);
        this.carry_to(place(112., 105.), NONE, cx);
        this.land(cx);
        assert!(this.has_let_go() && !this.has_changes());
        // It stays where it was let go.
        this.carry_to(place(130., 130.), NONE, cx);
    });
    cx.run_until_parked();
    all_has_caught_up(&view, cx);
    assert_eq!(part(&view, cx, "R1"), (112., 105., 0.));
    assert!(is_joined(&view, cx));
}

/// Where the teardrops of the pad of R1 begin, from the middle of that pad.
fn teardrops(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<[f64; 2]> {
    let (x, y, _) = part(view, cx, "R1");
    view.read_with(cx, |this, _| {
        let all = this.design.board.zones.iter().filter(|zone| zone.teardrop);
        let near = |zone: &std::sync::Arc<ecad_model::Zone>| {
            let of_pad = |p: &Point| [p.x as f64 / 1e6 - x - 0.825, p.y as f64 / 1e6 - y];
            zone.outline[0].iter().map(of_pad).find(|p| p[0].hypot(p[1]) < 1.)
        };
        all.filter_map(near).collect()
    })
}

#[gpui::test]
fn teardrops_go_with_the_part_in_the_same_step(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    run(&view, cx, "tear");
    copper_jobs::press(cx, "addtears");
    let zones = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.design.board.zones.clone());
    let (before, there) = (zones(cx), teardrops(&view, cx).len());
    assert_eq!(there, 1);
    drag(&view, cx, &[(110., 100.), (111., 102.), (112., 105.)], NONE);
    // The old ones are not in the picture.
    let hidden = view.read_with(cx, |this, _| {
        this.editing.carried.as_ref().unwrap().brought.replaced.clone()
    });
    assert!(hidden.iter().any(|item| matches!(item, Item::Zone(_))), "{hidden:?}");
    let_go(cx);
    all_has_caught_up(&view, cx);
    assert_eq!((teardrops(&view, cx).len(), zones(cx).len()), (there, before.len()));
    view.read_with(cx, |this, _| {
        assert_eq!(this.selection, Selection::Parts(vec![0]));
        assert_eq!(this.editing.history.labels().last(), Some("Move R1"));
    });
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    all_has_caught_up(&view, cx);
    let outlines = |zones: &[std::sync::Arc<ecad_model::Zone>]| -> Vec<_> {
        zones.iter().map(|zone| zone.outline.clone()).collect()
    };
    assert_eq!(outlines(&zones(cx)), outlines(&before));
    view.read_with(cx, |this, _| assert_eq!(this.selection, Selection::Parts(vec![0])));
}

#[gpui::test]
fn a_via_that_lands_on_another_layer_s_track_is_told(cx: &mut TestAppContext) {
    let file = Copy::new();
    // A via in the right pad of R1, and a track on the back that R1 is moved over.
    let more = r#"	(via (at 110.825 100) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "OUT") (uuid "77000000-0000-4000-8000-000000000001"))
	(segment (start 105 106) (end 118 106) (width 0.2) (layer "B.Cu") (net "IN") (uuid "77000000-0000-4000-8000-000000000002"))
	(embedded"#;
    let text = file.text();
    let end = text.rfind("\t(embedded").unwrap();
    fs::write(
        file.path(),
        text[..end].to_owned() + more + &text[end + "\t(embedded".len()..],
    )
    .unwrap();
    let (view, cx) = window(&file, cx);
    drag(&view, cx, &[(110., 100.), (110., 103.), (110., 106.)], NONE);
    let_go(cx);
    assert_eq!(part(&view, cx, "R1"), (110., 106., 0.));
    let told = said(&view, cx);
    assert!(
        told.ends_with("1 via of the part has no room here. Move the part or undo."),
        "{told}"
    );
}
