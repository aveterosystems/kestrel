//! Tests of watching the assistant's draft while it grows.

use ecad_assist::{Event, Tools};
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::{
    asking::Heard,
    tests::{ask, talk},
};
use crate::workspace::{View, Workspace};

/// Has a tool do something the way it does while the agent works, and hears what it tells the window.
fn use_tool(view: &Entity<Workspace>, name: &str, given: serde_json::Value, cx: &mut VisualTestContext) {
    let (send, heard) = async_channel::unbounded();
    let reader = view.read_with(cx, |this, _| this.reader(&send));
    reader.call(name, &given).unwrap();
    view.update(cx, |this, cx| {
        while let Ok(heard) = heard.try_recv() {
            this.hear_from_agent(heard, cx);
        }
    });
}

#[gpui::test]
fn the_draft_is_watched_while_it_grows(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    let own = view.update(cx, |this, cx| {
        this.renew_known();
        ask(this, "Unroute VDD", cx);
        this.set_view(View::Schematic, cx);
        this.design.board.tracks.len()
    });
    use_tool(&view, "unroute", json!({ "nets": "VDD" }), cx);
    let film = |this: &Workspace, cx: &gpui::App| !this.board_canvas.read(cx).drawer().film.is_empty();
    view.update_in(cx, |this, window, cx| {
        let draft = this.watched().expect("it is on show");
        assert!(draft.design.board.tracks.len() < own && this.design.board.tracks.len() == own);
        assert!(film(this, cx) && this.view == View::Board && !this.has_proposal());
        // It can't be edited, and an undo takes the user back to the board as it is.
        assert!(this.refuses_to_edit(cx) && !this.can_edit());
        this.run("undo", window, cx);
        assert!(this.watched().is_none());
        assert!(!film(this, cx));
        assert!(this.can_edit());
    });
    // Whoever has gone back to their own design is left there.
    use_tool(&view, "unroute", json!({ "nets": "GND" }), cx);
    view.update(cx, |this, cx| {
        assert!(this.watched().is_none() && !film(this, cx));
        this.watch_draft(true, cx);
        assert!(this.watched().is_some() && film(this, cx));
    });
    use_tool(&view, "undo_action", json!({}), cx);
    use_tool(&view, "undo_action", json!({}), cx);
    view.update(cx, |this, cx| assert!(this.watched().is_none() && !film(this, cx)));
}

#[gpui::test]
fn what_was_watched_becomes_the_proposal_and_is_back_when_nobody_answers(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    view.update(cx, |this, cx| {
        this.renew_known();
        ask(this, "Unroute VDD", cx);
    });
    use_tool(&view, "unroute", json!({ "nets": "VDD" }), cx);
    let film = |this: &Workspace, cx: &gpui::App| !this.board_canvas.read(cx).drawer().film.is_empty();
    view.update(cx, |this, cx| {
        this.hear_from_agent(Heard::Agent(Event::Done { is_stopped: false }), cx);
        assert!(this.watched().is_none() && this.is_trying() && film(this, cx));
    });
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        this.show_proposal(false, cx);
        assert!(!film(this, cx));
        this.show_proposal(true, cx);
        // Nobody is there to answer, so it is put before the user again at once.
        this.ask_words("And GND".to_owned(), cx);
        assert!(this.is_trying() && this.watched().is_none() && film(this, cx));
    });
}
