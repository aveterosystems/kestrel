use ecad_edit::{Command, Item, StackEdit};

use super::{counting::compare_with_engine, *};

const CROSSING: Kind = Kind::Board(drc::Kind::TracksCrossing);

/// Takes away the two tracks that cross.
fn delete_crossing() -> Command {
    Command::Delete {
        items: vec![Item::Track(4), Item::Track(5)],
    }
}

/// How often each set has run.
fn runs(this: &Workspace) -> [u32; 2] {
    Set::ALL.map(|set| this.checks.of(set).run)
}

#[gpui::test]
fn the_board_is_checked_again_after_an_edit_and_after_undoing_it(cx: &mut TestAppContext) {
    let (view, cx) = shown("following", true, cx);
    view.update(cx, |this, cx| {
        assert_eq!(runs(this), [1, 1]);
        let before = found(this, Set::Board);
        let close = before.all.iter().position(|f| f.kind == CLOSE && !f.is_accepted());
        this.choose_finding(Set::Board, close.unwrap(), cx);
        assert!(!this.selected_items().is_empty());
        assert!(!this.flags_on(DrawingId::Board).is_empty());
        this.edit(&delete_crossing(), cx).unwrap();
        assert!(this.is_out_of_date(Set::Board));
        assert!(this.flags_on(DrawingId::Board).is_empty() && this.chosen_marks(DrawingId::Board).is_empty());
        let words = this.checks_state(Set::Board).unwrap();
        assert_eq!(words, "The board has changed since the last check.");
        assert!(this.checks_status().iter().any(|part| part.words == "Out of date"));
        assert!(
            this.selected_items().is_empty(),
            "what it was about may be something else now"
        );
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert!(!this.is_out_of_date(Set::Board));
        assert_eq!(runs(this), [2, 1], "the schematic is as it was");
        assert!(!kinds(&found(this, Set::Board)).contains(&CROSSING));
        compare_with_engine(this, "after an edit");
        // The finding that is looked at stays.
        let (chosen, finding) = this.chosen_finding().expect("it is still wrong");
        assert_eq!((finding.kind, chosen.gap.is_some()), (CLOSE, true));
        assert!(!this.selected_items().is_empty());
        assert!(!this.flags_on(DrawingId::Board).is_empty());
        this.run("undo", window, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert_eq!(runs(this), [3, 1]);
        assert!(kinds(&found(this, Set::Board)).contains(&CROSSING));
        compare_with_engine(this, "after undoing it");
    });
}

#[gpui::test]
fn the_board_is_checked_again_when_its_vias_are_limited(cx: &mut TestAppContext) {
    let (view, cx) = shown("limiting-vias", true, cx);
    view.update(cx, |this, cx| {
        this.edit(&Command::Stack(StackEdit::LimitVias(true)), cx).unwrap();
        assert!(this.is_out_of_date(Set::Board));
    });
    cx.run_until_parked();
    view.update(cx, |this, _| assert_eq!(runs(this), [2, 1]));
}

#[gpui::test]
fn the_board_is_checked_again_when_signal_checks_are_switched_on(cx: &mut TestAppContext) {
    let (view, cx) = shown("signal-checks", true, cx);
    view.update(cx, |this, cx| {
        let crosstalk = ecad_model::SignalChecks {
            crosstalk: true,
            ..Default::default()
        };
        this.edit(&Command::SignalChecks(crosstalk), cx).unwrap();
        assert!(this.is_out_of_date(Set::Board));
    });
    cx.run_until_parked();
    view.update(cx, |this, _| assert_eq!(runs(this), [2, 1]));
}

#[gpui::test]
fn an_edit_during_a_run_is_checked_after_it(cx: &mut TestAppContext) {
    let (view, cx) = shown("during", true, cx);
    view.update_in(cx, |this, window, cx| {
        this.run("drc", window, cx);
        assert!(this.checks.of(Set::Board).is_running());
        this.edit(&delete_crossing(), cx).unwrap();
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert!(!this.is_out_of_date(Set::Board));
        compare_with_engine(this, "after an edit during a run");
    });
}

#[gpui::test]
fn checks_that_were_stopped_stay_so_after_an_edit(cx: &mut TestAppContext) {
    let (view, cx) = shown("stay-stopped", true, cx);
    view.update_in(cx, |this, window, cx| {
        this.run("drc", window, cx);
        this.stop_checks(cx);
        this.edit(&delete_crossing(), cx).unwrap();
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert!(matches!(this.checks.of(Set::Board).state, State::Stopped));
        assert_eq!(runs(this), [1, 1]);
        this.run("drc", window, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, _| compare_with_engine(this, "asked for again"));
}

#[gpui::test]
fn what_the_board_lacks_follows_an_edit_of_the_schematic(cx: &mut TestAppContext) {
    let (view, cx) = shown("lacks", true, cx);
    let lacks = |cx: &VisualTestContext| -> Vec<ecad_model::Point> {
        view.read_with(cx, |this, _| {
            let board = found(this, Set::Board);
            let missing = board
                .all
                .iter()
                .filter(|f| f.kind == Kind::Board(drc::Kind::MissingFootprint));
            let on_sheet = |f: &super::super::finding::Finding| match f.place {
                Place::Sheet { at, .. } => Some(at),
                Place::Board { .. } => None,
            };
            missing.filter_map(on_sheet).collect()
        })
    };
    let run = |cx: &mut VisualTestContext, id| {
        view.update_in(cx, |this, window, cx| this.run(id, window, cx));
        cx.run_until_parked();
    };
    let before = lacks(cx);
    assert_eq!(before.len(), 1);
    view.update_in(cx, |this, _, cx| {
        this.set_view(View::Schematic, cx);
        this.select(Selection::Drawn(vec![(0, ecad_nets::Item::Symbol(0))]), false, cx);
        assert!(this.nudge_on_sheet("Right", cx));
    });
    cx.run_until_parked();
    assert!(
        lacks(cx).len() == 1 && lacks(cx) != before,
        "the mark goes with the part"
    );
    run(cx, "delete");
    assert_eq!(lacks(cx), [], "nothing is left to be missing");
    run(cx, "undo");
    run(cx, "undo");
    assert_eq!(lacks(cx), before);
}
