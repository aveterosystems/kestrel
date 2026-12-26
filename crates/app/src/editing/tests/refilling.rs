//! The copper of areas, which follows every edit.

use ecad_model::ZoneFill;

use super::*;
use crate::{
    checks::{Set, State, strokes_of},
    refilling::Wanted,
};

/// The connector, whose pad stands in the only area.
const J1: Item = Item::Footprint(1);

/// The small board, with a connector that can be moved and a via to the area, so that it is joined to something.
pub(super) fn with_area() -> Copy {
    let file = Copy::new();
    let changes = [
        ("(via blind", "(via"),
        (r#"(layers "F.Cu" "In1.Cu")"#, r#"(layers "F.Cu" "B.Cu")"#),
        ("Pin_1x01\"\n\t\t(locked yes)", "Pin_1x01\""),
    ];
    let change = |text: String, (from, to)| {
        assert!(text.contains(from));
        text.replace(from, to)
    };
    fs::write(file.path(), changes.into_iter().fold(file.text(), change)).unwrap();
    file
}

pub(super) fn copper(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<ZoneFill> {
    view.read_with(cx, |this, _| this.design.board.zones[0].fills.clone())
}

/// What the areas of a board should have, worked out from nothing.
pub(super) fn right_copper(board: &Board) -> Vec<ZoneFill> {
    let rules = ecad_rules::Rules::new(board, &Default::default(), strokes_of);
    let filled = ecad_fill::fill(rules, &Default::default()).unwrap();
    filled.fills(ecad_rules::ItemId::Zone(0))
}

/// Moves the connector by a step of the grid.
pub(super) fn nudge(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        this.select(Selection::of([J1]), false, cx);
        this.nudge_key("Right", cx);
    });
}

pub(super) fn switch_off(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        this.switch_refilling(cx);
        assert!(!this.settings.refill);
    });
}

#[gpui::test]
fn copper_follows_a_part_and_comes_back_with_an_undo(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    let first = copper(&view, cx);
    drag(&view, cx, &[(130., 100.), (132., 102.), (135., 105.)], NONE);
    // The areas are not touched before the part has landed.
    assert_eq!(copper(&view, cx), first);
    let_go(cx);
    let moved = copper(&view, cx);
    view.read_with(cx, |this, _| {
        assert!(!this.areas_are_old() && !moved.is_empty() && moved != first);
        assert_eq!(moved, right_copper(&this.design.board));
        // It is still selected, and its move is the only step.
        assert_eq!(this.selection, Selection::of([J1]));
        assert_eq!(this.command_title("undo"), "Undo move");
    });
    all_has_caught_up(&view, cx);

    // At once, before anything runs in the background.
    view.update(cx, |this, cx| {
        assert!(this.run_edit("undo", cx));
        assert_eq!(this.design.board.zones[0].fills, first);
        assert!(!this.will_refill() && !this.has_changes());
        assert!(this.run_edit("redo", cx));
        assert_eq!(this.design.board.zones[0].fills, moved);
        assert!(!this.will_refill());
    });
    cx.run_until_parked();
    all_has_caught_up(&view, cx);

    run(&view, cx, "save");
    assert!(!cx.has_pending_prompt());
    assert_eq!(file.board().zones[0].fills, moved);
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
}

#[gpui::test]
fn an_edit_during_a_refill_starts_it_over(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    // Saved at once, while the first of them is still being filled for.
    for _ in 0..3 {
        nudge(&view, cx);
    }
    view.update_in(cx, |this, window, cx| {
        assert!(this.will_refill());
        this.run("save", window, cx);
    });
    nudge(&view, cx);
    cx.run_until_parked();
    let saved = file.board();
    assert_eq!(place(&saved, "J1").0, 134.);
    assert_eq!(saved.zones[0].fills, right_copper(&saved));
    assert_eq!(copper(&view, cx), saved.zones[0].fills);
}

#[gpui::test]
fn stopping_leaves_the_areas_and_says_so(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    let first = copper(&view, cx);
    nudge(&view, cx);
    run(&view, cx, "stoprefill");
    assert_eq!(copper(&view, cx), first);
    view.read_with(cx, |this, _| {
        assert_eq!(this.areas_status().as_deref(), Some("Areas out of date"));
        // The checks wait no longer, and say what they were about.
        assert!(matches!(this.checks.of(Set::Board).state, State::Done));
        assert!(!this.is_out_of_date(Set::Board));
        assert!(this.not_checked(Set::Board)[0].starts_with("Copper areas are out of date"));
    });
    // The next edit fills them all the same.
    nudge(&view, cx);
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(this.areas_status(), None);
        assert_eq!(this.design.board.zones[0].fills, right_copper(&this.design.board));
    });
}

#[gpui::test]
fn old_copper_is_never_saved_unasked(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    let first = copper(&view, cx);
    switch_off(&view, cx);
    nudge(&view, cx);
    run(&view, cx, "save");
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(place(&file.board(), "J1").0, 130.);

    run(&view, cx, "save");
    cx.simulate_prompt_answer("Save as it is");
    cx.run_until_parked();
    assert_eq!(place(&file.board(), "J1").0, 131.);
    assert_eq!(file.board().zones[0].fills, first);

    // That was about one state of the board, and not about the next.
    nudge(&view, cx);
    run(&view, cx, "save");
    cx.simulate_prompt_answer("Refill and save");
    cx.run_until_parked();
    let saved = file.board();
    assert_eq!(place(&saved, "J1").0, 132.);
    assert_eq!(saved.zones[0].fills, right_copper(&saved));
}

#[gpui::test]
fn a_copy_of_the_project_gets_new_copper_too(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    switch_off(&view, cx);
    nudge(&view, cx);
    run(&view, cx, "savecopy");
    cx.simulate_new_path_selection(|_| Some(file.0.join("copy")));
    cx.run_until_parked();
    assert!(!file.0.join("copy").exists());
    cx.simulate_prompt_answer("Refill and save");
    cx.run_until_parked();
    let path = file.0.join("copy/copy.kicad_pcb");
    let copy = ecad_kicad::load_board(&path).unwrap().board;
    assert_eq!(place(&copy, "J1").0, 131.);
    assert_eq!(copy.zones[0].fills, right_copper(&copy));
}

#[gpui::test]
fn a_refill_that_was_asked_for_is_a_step(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    let theirs = copper(&view, cx);
    // Without an edit nothing is touched by itself, but whoever asks gets our own copper.
    view.read_with(cx, |this, _| assert!(!this.has_changes()));
    assert!(view.read_with(cx, |this, _| this.why_not("refillchosen").is_some()));
    view.update(cx, |this, cx| this.select(Selection::of([Item::Zone(0)]), false, cx));
    run(&view, cx, "refillchosen");
    let ours = copper(&view, cx);
    view.read_with(cx, |this, _| {
        assert!(ours != theirs && ours == right_copper(&this.design.board));
        assert_eq!(this.command_title("undo"), "Undo refill areas");
        assert_eq!(this.selection, Selection::of([Item::Zone(0)]));
    });
    run(&view, cx, "undo");
    assert_eq!(copper(&view, cx), theirs);
    run(&view, cx, "redo");
    assert_eq!(copper(&view, cx), ours);
    run(&view, cx, "refill");
    assert_eq!(said(&view, cx), "Copper areas are up to date.");

    // Going back a step takes back the asking as well.
    run(&view, cx, "undo");
    view.update(cx, |this, cx| {
        this.refill(Wanted::All, cx);
        this.run_edit("redo", cx);
        assert!(!this.will_refill());
    });
}

#[gpui::test]
fn areas_are_left_alone_when_the_rules_of_the_project_cannot_be_read(cx: &mut TestAppContext) {
    let file = with_area();
    fs::write(
        file.path().with_extension("kicad_dru"),
        "(version 1)\n(rule bad (constraint clearance",
    )
    .unwrap();
    let (view, cx) = window(&file, cx);
    let first = copper(&view, cx);
    nudge(&view, cx);
    cx.run_until_parked();
    assert_eq!(copper(&view, cx), first);
    view.read_with(cx, |this, _| {
        assert_eq!(this.areas_status().as_deref(), Some("Areas out of date"));
    });
    run(&view, cx, "save");
    cx.simulate_prompt_answer("Save as it is");
    cx.run_until_parked();
    assert_eq!(place(&file.board(), "J1").0, 131.);
}

/// The lines of a file but for those that hold the copper of areas.
fn without_fills(text: &str) -> Vec<&str> {
    let mut end = None;
    let keep = |line: &&str| {
        if let Some(indent) = line.strip_suffix("(filled_polygon") {
            end = Some(format!("{indent})"));
        }
        let is_inside = end.is_some();
        end = end.take().filter(|end| end != line);
        !is_inside
    };
    text.lines().filter(keep).collect()
}

/// Only the part and the areas near it are written again, and what is read back is what the window shows.
#[gpui::test]
#[ignore = "needs the corpus"]
fn only_areas_near_the_part_change_in_a_real_board(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    for name in DEMOS {
        let (_copy, path) = demo(name);
        let text = fs::read_to_string(&path).unwrap();
        let before = ecad_kicad::load_board(&path).unwrap().board;
        nudge_a_part_of(&path, &view, cx);
        run(&view, cx, "save");
        assert!(!cx.has_pending_prompt(), "{name}");
        let after = fs::read_to_string(&path).unwrap();
        let (old, new) = (without_fills(&text), without_fills(&after));
        let changed: Vec<_> = old.iter().zip(&new).filter(|(a, b)| a != b).collect();
        let first = &changed[..changed.len().min(3)];
        assert_eq!((old.len(), changed.len()), (new.len(), 1), "{name}: {first:?}");
        let saved = ecad_kicad::load_board(&path).unwrap().board;
        let others = before
            .zones
            .iter()
            .zip(saved.zones.iter())
            .filter(|(a, b)| a.fills != b.fills)
            .count();
        println!("{name}: {others} of {} areas have new copper", saved.zones.len());
        assert!((1..saved.zones.len()).contains(&others), "{name}");
        view.read_with(cx, |this, _| {
            for (n, (ours, theirs)) in this.design.board.zones.iter().zip(saved.zones.iter()).enumerate() {
                // Not `assert_eq`, which would print millions of corners.
                assert!(ours.fills == theirs.fills, "{name}: area {n} on {:?}", ours.net);
            }
        });
    }
}
