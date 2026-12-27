//! Changes to the schematic proposed by the assistant: looking at them, and accepting them together with the board's.

use std::sync::Arc;

use ecad_actions::{Draft, Start, Watch, find};
use ecad_nets::Nets;
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use crate::{
    checks::Set,
    design::Design,
    example,
    proposals::{Offer, State, TRYING},
    workspace::{View, Workspace, tests::open},
};

/// Another value for R1, and with it VDD without tracks if the board is to change as well.
fn propose(view: &Entity<Workspace>, value: &str, on_board: bool, cx: &mut VisualTestContext) {
    let mut steps = vec![("set_fields", json!({ "parts": { "R1": { "Value": value } } }))];
    if on_board {
        steps.push(("unroute", json!({ "nets": "VDD" })));
    }
    propose_steps(view, &steps, cx);
}

fn propose_steps(view: &Entity<Workspace>, steps: &[(&str, Value)], cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        let start = Start {
            board: this.design.board.clone(),
            schematic: (*this.design.schematic).clone(),
            settings: this.design.demands.board.clone().unwrap(),
            ..Start::default()
        };
        let mut draft = Draft::new(start).unwrap();
        for (name, given) in steps {
            draft.take(find(name).unwrap(), given, Watch::default()).unwrap();
        }
        let after = Arc::new(Design {
            board: draft.board().clone(),
            schematic: Arc::new(draft.schematic().clone()),
            nets: Arc::new(Nets::build(draft.schematic())),
            ..Design::clone(&this.design)
        });
        let now = this.before();
        let after = now.of_design(after).afresh();
        let state = |checks| State {
            checks,
            found: [None, None],
            setup: Default::default(),
        };
        let offer = Offer {
            said: draft.steps().iter().map(|step| step.said.clone()).collect(),
            commands: draft.commands(),
            whole: None,
            made: draft.made().clone(),
            unread: vec![],
            sheets: Some(draft.schematic().clone()),
            now: state(now),
            after: state(after),
            limit: 85.,
        };
        this.propose(offer, cx);
    });
    cx.run_until_parked();
}

/// What R1 is on its sheet, how many tracks the board has, and whether there is something to undo in either.
fn stand(view: &Entity<Workspace>, cx: &VisualTestContext) -> (String, usize, [bool; 2]) {
    view.read_with(cx, |this, _| {
        let design = &this.design;
        let (at, symbol) = design.facts.symbols["R1"][0];
        let sheet = &design.schematic.sheets[design.schematic.instances[at].sheet];
        let value = ecad_nets::property(&sheet.symbols[symbol as usize].properties, "Value");
        let steps = [this.editing.history().depth() > 0, this.drafting.history().depth() > 0];
        (value.unwrap().to_owned(), design.board.tracks.len(), steps)
    })
}

fn run(view: &Entity<Workspace>, id: &'static str, cx: &mut VisualTestContext) {
    let view = view.clone();
    cx.update(|window, cx| view.update(cx, |this, cx| this.run(id, window, cx)));
    cx.run_until_parked();
}

#[gpui::test]
fn a_proposal_on_the_sheets_is_looked_at_and_taken_over(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |this, cx| this.set_view(View::Board, cx));
    let before = stand(&view, cx);
    propose(&view, "4k99", false, cx);
    view.read_with(cx, |this, _| {
        // It goes where there is something to see.
        assert!(this.is_trying() && this.view == View::Schematic);
        assert_eq!(this.proposal_sheet_marks().len(), 4);
        assert!(this.proposal_marks().is_empty() && this.proposal_shows_on(false) && !this.proposal_shows_on(true));
        assert_eq!(this.own_sheets().depth(), 0);
        assert_eq!(this.why_not("delete").as_deref(), Some(TRYING));
    });
    assert_eq!(stand(&view, cx).0, "4k99");

    // An undo takes the user back to the sheets as they are.
    run(&view, "undo", cx);
    assert_eq!(stand(&view, cx), before);
    view.read_with(cx, |this, _| {
        assert!(this.has_proposal() && this.proposal_fits() && !this.drafting.is_behind())
    });
    view.update(cx, |this, cx| this.accept_proposal(cx));
    cx.run_until_parked();
    assert_eq!(stand(&view, cx), ("4k99".to_owned(), before.1, [false, true]));
    run(&view, "undo", cx);
    assert_eq!(stand(&view, cx), before);
}

#[gpui::test]
fn what_is_done_to_both_is_undone_together(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    let before = stand(&view, cx);
    propose(&view, "4k99", true, cx);
    view.update(cx, |this, cx| this.accept_proposal(cx));
    cx.run_until_parked();
    let after = stand(&view, cx);
    assert_eq!((&*after.0, after.2), ("4k99", [true, true]));
    assert!(after.1 < before.1);
    run(&view, "undo", cx);
    assert_eq!(stand(&view, cx), before);
    run(&view, "redo", cx);
    assert_eq!(stand(&view, cx), after);
    propose(&view, "5k1", false, cx);
    view.update(cx, |this, cx| this.reject_proposal(cx));
    cx.run_until_parked();
    assert_eq!(stand(&view, cx), after);
}

/// The nets of the sheets follow later than the board, and the board is compared with both.
#[gpui::test]
fn the_board_is_checked_against_the_nets_after_an_undo(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    let found = |cx: &mut VisualTestContext| {
        view.read_with(cx, |this, _| {
            let findings = this.checks.of(Set::Board).findings.as_ref().unwrap();
            (findings.errors, findings.warnings)
        })
    };
    view.update(cx, |this, cx| this.run_checks(Set::Board, cx));
    cx.run_until_parked();
    let before = found(cx);
    let steps = [
        ("remove_from_sheet", json!({ "parts": ["R1"] })),
        ("unroute", json!({ "nets": "VDD" })),
    ];
    propose_steps(&view, &steps, cx);
    view.update(cx, |this, cx| this.accept_proposal(cx));
    cx.run_until_parked();
    assert_ne!(found(cx), before);
    run(&view, "undo", cx);
    assert_eq!(found(cx), before);
}
