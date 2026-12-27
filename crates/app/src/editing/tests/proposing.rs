//! Changes proposed by the assistant: looking at them, and accepting or rejecting them.

use std::sync::Arc;

use ecad_actions::{Draft, Start, Watch, find, loads::loads_of};
use ecad_needs::Corrections;
use ecad_sim::Setup;
use serde_json::{Value, json};

use super::*;
use crate::{
    checks::Before,
    design::Design,
    proposals::{Offer, State, TRYING},
};

/// The nets that are open, routed in a draft and put before the user.
fn propose(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    propose_after(&[("route_nets", json!({}))], view, cx);
}

pub(super) fn propose_after(actions: &[(&str, Value)], view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        let start = Start {
            board: this.design.board.clone(),
            settings: this.design.demands.board.clone().unwrap(),
            ..Start::default()
        };
        let mut draft = Draft::new(start).unwrap();
        for (name, given) in actions {
            draft.take(find(name).unwrap(), given, Watch::default()).unwrap();
        }
        let checks = this.before();
        let after = Arc::new(Design {
            board: draft.board().clone(),
            ..Design::clone(&this.design)
        });
        let after = checks.of_design(after).afresh();
        let state = |checks: Before| {
            let mut setup = Setup::default();
            setup.set_loads(loads_of(&checks.design().board));
            let found = [None, None];
            State { checks, found, setup }
        };
        let offer = Offer {
            said: draft.steps().iter().map(|step| step.said.clone()).collect(),
            commands: draft.commands(),
            whole: None,
            made: draft.made().clone(),
            unread: vec![],
            sheets: None,
            now: state(checks),
            after: state(after),
            limit: 85.,
        };
        this.propose(offer, cx);
    });
    cx.run_until_parked();
}

/// Tracks, connections to route, and steps that can be undone and done again.
fn stand(view: &Entity<Workspace>, cx: &VisualTestContext) -> (usize, usize, usize, Option<&'static str>) {
    view.read_with(cx, |this, _| {
        let history = this.editing.history();
        let missing = this.connections.as_ref().unwrap().missing;
        (
            this.design.board.tracks.len(),
            missing,
            history.depth(),
            history.to_redo(),
        )
    })
}

fn nudge(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        this.select(Selection::Parts(vec![0]), false, cx);
        assert!(this.nudge_key("Right", cx));
        this.end_nudging();
    });
}

pub(super) fn show(view: &Entity<Workspace>, cx: &mut VisualTestContext, on: bool) {
    view.update(cx, |this, cx| this.show_proposal(on, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn a_proposal_is_looked_at_and_nothing_is_left_of_that(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    // There is a step to undo and one to do again, and both have to stay.
    nudge(&view, cx);
    nudge(&view, cx);
    run(&view, cx, "undo");
    let before = stand(&view, cx);
    let board = file.text();
    let selected = view.read_with(cx, |this, _| this.selection.clone());
    propose(&view, cx);
    let shown = stand(&view, cx);
    assert!(shown.0 > before.0 && shown.1 < before.1, "{before:?} {shown:?}");
    view.read_with(cx, |this, _| {
        assert!(this.is_trying() && !this.proposal_marks().is_empty());
    });
    all_has_caught_up(&view, cx);

    // It can't be edited, and an undo takes the user back to the board as it is.
    run(&view, cx, "delete");
    assert_eq!(said(&view, cx), TRYING);
    assert_eq!(stand(&view, cx), shown);
    run(&view, cx, "undo");
    assert_eq!(stand(&view, cx), before);
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| {
        assert!(this.has_proposal() && this.proposal_fits() && this.proposal_marks().is_empty());
        assert_eq!(this.selection, selected);
    });

    show(&view, cx, true);
    assert_eq!(stand(&view, cx), shown);
    // What is saved is the user's own board.
    run(&view, cx, "save");
    assert_eq!(stand(&view, cx), before);
    assert_ne!(file.text(), board);
    assert_eq!(file.board().tracks.len(), before.0);

    view.update(cx, |this, cx| this.reject_proposal(cx));
    assert_eq!(stand(&view, cx), before);
    view.read_with(cx, |this, _| assert!(!this.has_proposal()));
}

#[gpui::test]
fn an_accepted_proposal_is_one_step_to_undo(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = stand(&view, cx);
    propose(&view, cx);
    let shown = stand(&view, cx);
    view.read_with(cx, |this, _| assert!(this.is_trying() && !this.has_changes()));
    show(&view, cx, false);
    view.update(cx, |this, cx| this.accept_proposal(cx));
    cx.run_until_parked();
    let accepted = stand(&view, cx);
    assert_eq!((accepted.0, accepted.1, accepted.2), (shown.0, shown.1, before.2 + 1));
    view.read_with(cx, |this, _| {
        assert!(!this.has_proposal() && this.can_edit() && this.has_changes());
    });
    run(&view, cx, "undo");
    assert_eq!(
        stand(&view, cx),
        (before.0, before.1, before.2, Some("Assistant's changes"))
    );
}

#[gpui::test]
fn a_proposal_for_a_board_that_changed_is_not_put_on_it(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    propose(&view, cx);
    show(&view, cx, false);
    nudge(&view, cx);
    let before = stand(&view, cx);
    view.update(cx, |this, cx| {
        assert!(!this.proposal_fits());
        this.accept_proposal(cx);
    });
    assert_eq!(stand(&view, cx), before);
    view.read_with(cx, |this, _| assert!(this.has_proposal()));
    // Back where it was made, it fits again.
    run(&view, cx, "undo");
    view.read_with(cx, |this, _| assert!(this.proposal_fits()));
}

#[gpui::test]
fn layout_needs_come_with_a_proposal_and_go_with_it(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let said = |cx: &VisualTestContext| view.read_with(cx, |this, _| Corrections::on(&this.design.board).needs.len());
    let name = view.read_with(cx, |this, _| this.design.board.footprints[0].reference().to_owned());
    let needs = json!({ "needs": [{ "ask": "edge", "of": [name], "why": "The case.", "source": "user" }] });
    let actions = [("set_layout_needs", needs), ("route_nets", json!({}))];
    propose_after(&actions, &view, cx);
    show(&view, cx, false);
    assert_eq!(said(cx), 0, "nothing of it is in force yet");
    view.update(cx, |this, cx| this.reject_proposal(cx));
    assert_eq!(said(cx), 0);

    propose_after(&actions, &view, cx);
    show(&view, cx, false);
    let before = stand(&view, cx);
    view.update(cx, |this, cx| this.accept_proposal(cx));
    cx.run_until_parked();
    assert_eq!((said(cx), stand(&view, cx).2), (1, before.2 + 1));
    run(&view, cx, "save");
    cx.run_until_parked();
    assert_eq!(
        Corrections::on(&open_design(&file.path()).unwrap().board).needs.len(),
        1
    );
    // One undo takes back the tracks and the need.
    run(&view, cx, "undo");
    let after = stand(&view, cx);
    assert_eq!((said(cx), after.0, after.2), (0, before.0, before.2));
    run(&view, cx, "redo");
    assert_eq!(said(cx), 1);

    // An offer that was made before a need was taken away is of another design.
    propose(&view, cx);
    show(&view, cx, false);
    let none = ecad_edit::Command::LayoutNeeds(None);
    view.update(cx, |this, cx| this.edit(&none, cx));
    view.read_with(cx, |this, _| assert!(!this.proposal_fits()));
}
