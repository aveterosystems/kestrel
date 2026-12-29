//! Smoothing tracks from the menu: one of them, all of the board, and what can't be done.

use super::{refilling::with_area, *};

/// The small board with its track as a jog and a square corner, from the pad to the via.
fn with_jog(locked: bool) -> Copy {
    let file = with_area();
    let text = file.text();
    let (start, via) = (text.find("\t(segment").unwrap(), text.find("\t(via").unwrap());
    let places = [
        (110.825, 100.),
        (113., 100.),
        (113.1, 100.1),
        (121., 100.1),
        (121., 110.),
    ];
    let legs = places.windows(2).enumerate().map(|(n, leg)| {
        let lock = if locked { "\n\t\t(locked yes)" } else { "" };
        format!(
            "\t(segment\n\t\t(start {} {})\n\t\t(end {} {})\n\t\t(width 0.25){lock}\n\t\t(layer \"F.Cu\")\n\t\t(net \"OUT\")\n\t\t(uuid \"50000000-0000-4000-8000-00000000000{n}\")\n\t)\n",
            leg[0].0, leg[0].1, leg[1].0, leg[1].1
        )
    });
    fs::write(
        file.path(),
        text[..start].to_owned() + &legs.collect::<String>() + &text[via..],
    )
    .unwrap();
    file
}

fn smooth(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    run(view, cx, "smooth");
    all_has_caught_up(view, cx);
    said(view, cx)
}

/// The tracks as they lie, and which are selected.
fn standing(view: &Entity<Workspace>, cx: &VisualTestContext) -> (usize, Vec<Item>) {
    view.read_with(cx, |this, _| (this.design.board.tracks.len(), this.selection.things()))
}

#[gpui::test]
fn the_stretch_of_a_selected_track_is_smoothed_and_stays_selected(cx: &mut TestAppContext) {
    let file = with_jog(false);
    let (view, cx) = window(&file, cx);
    click(&view, cx, 118., 100.1);
    assert_eq!(standing(&view, cx), (4, vec![Item::Track(2)]));
    let said = smooth(&view, cx);
    assert!(said.starts_with("Smoothed 4 tracks. Corners: 3, now "), "{said}");
    assert!(
        said.contains("Right angles: 1, now 0.") && said.ends_with(" shorter."),
        "{said}"
    );
    let (count, selected) = standing(&view, cx);
    assert_eq!(selected.len(), count);
    run(&view, cx, "undo");
    assert_eq!(standing(&view, cx).0, 4);
    run(&view, cx, "redo");
    assert_eq!(smooth(&view, cx), "These tracks are smooth already.");
}

#[gpui::test]
fn with_nothing_selected_it_is_the_whole_board(cx: &mut TestAppContext) {
    let file = with_jog(false);
    let (view, cx) = window(&file, cx);
    let said = smooth(&view, cx);
    assert!(said.starts_with("Smoothed 4 tracks."), "{said}");
    assert_eq!(standing(&view, cx).1, []);
}

#[gpui::test]
fn it_says_what_to_select_and_leaves_locked_tracks(cx: &mut TestAppContext) {
    let file = with_jog(true);
    let (view, cx) = window(&file, cx);
    assert_eq!(smooth(&view, cx), "These tracks are locked. Unlock them first.");
    view.update(cx, |this, cx| this.select(Selection::of([Item::Via(0)]), false, cx));
    let why = "Select tracks or a net, or nothing for the whole board.";
    assert_eq!(smooth(&view, cx), why);
    assert_eq!(standing(&view, cx).0, 4);
}
