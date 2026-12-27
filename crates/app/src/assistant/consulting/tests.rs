//! Tests of the questions and the plan, from the tool to the window and back.

use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
    thread,
    time::Duration,
};

use ecad_assist::{Event, Standing, Tools};
use gpui::{Context, Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use crate::{
    assistant::{
        Account,
        asking::Heard,
        conversation::{Stands, State, What},
        tools::Reader,
    },
    example,
    workspace::{Workspace, tests::open},
};

/// A window with work under way, and the tools as Claude Code has them.
struct Trial<'a> {
    view: Entity<Workspace>,
    cx: &'a mut VisualTestContext,
    reader: Arc<Reader>,
    heard: async_channel::Receiver<Heard>,
}

type Answer = Result<String, String>;

impl<'a> Trial<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        let (view, cx) = open(example::design(), cx);
        let (send, heard) = async_channel::unbounded();
        let reader = view.update(cx, |this, cx| {
            this.switch_assistant(cx);
            this.assistant.account = Account::Stands(Standing::SignedIn(PathBuf::from("/nowhere/claude")));
            this.file = Some(PathBuf::from("/nowhere/board.kicad_pro"));
            this.renew_known();
            say(this, "Build it", cx);
            Reader {
                hand_over: Box::new(move |request, reply| drop(send.try_send(Heard::Request(request, reply)))),
                held: this.assistant.held.clone(),
                ..Reader::alone(this.assistant.known.clone(), this.assistant.bench.clone())
            }
        });
        let reader = Arc::new(reader);
        Self {
            view,
            cx,
            reader,
            heard,
        }
    }

    /// Uses a tool on a thread of its own, and hands to the window what it wants of it.
    fn begin(&mut self, name: &'static str, given: Value) -> thread::JoinHandle<Answer> {
        let reader = self.reader.clone();
        let call = thread::spawn(move || reader.call(name, &given));
        let heard = self.heard.recv_blocking().unwrap();
        self.view.update(self.cx, |this, cx| this.hear_from_agent(heard, cx));
        call
    }

    fn call(&mut self, name: &'static str, given: Value) -> Answer {
        self.begin(name, given).join().unwrap()
    }

    fn update<T>(&mut self, act: impl FnOnce(&mut Workspace, &mut Context<Workspace>) -> T) -> T {
        self.view.update(self.cx, act)
    }

    fn end_turn(&mut self) {
        self.update(|this, cx| this.hear_from_agent(Heard::Agent(Event::Done { is_stopped: false }), cx));
        self.cx.run_until_parked();
    }

    /// How each stage stands.
    fn stands(&mut self) -> Vec<Stands> {
        self.update(|this, _| {
            let plan = this.assistant.talk.plan().unwrap();
            plan.stages.iter().map(|stage| stage.stands).collect()
        })
    }

    /// The stage that the button goes on with.
    fn next(&mut self) -> Option<String> {
        self.update(|this, _| this.stage_to_go_on_with().map(|stage| stage.title.clone()))
    }
}

/// The user says something, as far as the panel goes.
fn say(this: &mut Workspace, words: &str, cx: &mut Context<Workspace>) {
    let now = cx.background_executor().now();
    this.assistant.held.store(false, Ordering::Relaxed);
    this.withdraw_proposal(cx);
    this.assistant.decided = None;
    this.assistant.talk.say(words.to_owned(), None, words.to_owned(), now);
}

fn two_questions() -> Value {
    let choice = |name: &str| json!({ "name": name, "why": "Suits 12 V" });
    json!({ "questions": [
        { "question": "Which driver?", "choices": [choice("DRV8871"), choice("DRV8833")] },
        { "question": "Which size?", "choices": ["50 × 40 mm", "60 × 60 mm"] },
    ] })
}

fn three_stages() -> Value {
    json!({ "stages": [
        { "title": "Circuit", "settled": ["12 V, 2 A"] },
        { "title": "Placement" },
        { "title": "Routing" },
    ] })
}

const UNROUTE: &str = "unroute";

#[gpui::test]
fn a_tool_waits_for_all_answers_and_the_time_is_left_out(cx: &mut TestAppContext) {
    let mut trial = Trial::new(cx);
    let call = trial.begin("ask_user", two_questions());
    trial.cx.executor().advance_clock(Duration::from_secs(600));
    trial.update(|this, cx| {
        this.answer_question("DRV8833".to_owned(), cx);
        this.assistant.talk.take_answer_back();
        this.answer_question("DRV8871".to_owned(), cx);
        assert!(this.assistant.talk.open_questions().is_some());
    });
    assert!(!call.is_finished());
    // An answer of one's own is typed into the box, and is no message.
    trial.view.update_in(trial.cx, |this, window, cx| {
        this.inputs
            .ask
            .update(cx, |input, cx| input.set_value("45 × 45 mm", window, cx));
        this.ask_assistant(window, cx);
        assert_eq!(this.assistant.talk.items.len(), 2);
    });
    assert_eq!(
        call.join().unwrap().unwrap(),
        "Which driver? DRV8871\nWhich size? 45 × 45 mm"
    );
    trial.cx.executor().advance_clock(Duration::from_secs(5));
    trial.end_turn();
    trial.update(|this, _| {
        let What::Message(message) = &this.assistant.talk.items[0].what else {
            panic!("no message");
        };
        assert_eq!(message.took, Some(Duration::from_secs(5)));
        assert_eq!(this.assistant.talk.items[1].state, State::Done);
    });
}

#[gpui::test]
fn stop_lets_go_of_a_question(cx: &mut TestAppContext) {
    let mut trial = Trial::new(cx);
    let call = trial.begin("ask_user", two_questions());
    trial.update(|this, cx| {
        this.stop_assistant(cx);
        assert!(this.assistant.talk.open_questions().is_none());
    });
    assert!(call.join().unwrap().unwrap_err().starts_with("Stopped."));
    trial.update(|this, cx| {
        this.hear_from_agent(Heard::Agent(Event::Done { is_stopped: true }), cx);
        assert_eq!(this.assistant.talk.items[1].state, State::Stopped);
    });
}

#[gpui::test]
fn another_conversation_lets_go_of_a_question(cx: &mut TestAppContext) {
    let mut trial = Trial::new(cx);
    let call = trial.begin("ask_user", two_questions());
    trial.update(|this, _| this.forget_assistant(false));
    assert!(call.join().unwrap().is_err());
}

#[gpui::test]
fn a_question_without_choices_is_refused(cx: &mut TestAppContext) {
    let trial = Trial::new(cx);
    let ask = |given: Value| trial.reader.call("ask_user", &given).unwrap_err();
    assert_eq!(ask(json!({ "questions": [] })), "Give one to 4 questions, and not 0.");
    let bare = json!({ "questions": [{ "question": "Which size?", "choices": [] }] });
    assert_eq!(ask(bare), "Give two to 5 choices for “Which size?”.");
}

#[gpui::test]
fn it_stops_after_a_stage_until_the_user_goes_on(cx: &mut TestAppContext) {
    let mut trial = Trial::new(cx);
    let said = trial.call("set_plan", three_stages()).unwrap();
    assert!(said.contains("Now do Circuit"), "{said}");
    trial.reader.call(UNROUTE, &json!({ "nets": "VDD" })).unwrap();
    let said = trial.call("finish_stage", json!({ "settled": ["VDD open"] })).unwrap();
    assert!(
        said.contains("End your turn") && said.contains("Do nothing of Placement"),
        "{said}"
    );
    let more = trial.reader.call(UNROUTE, &json!({ "nets": "GND" })).unwrap_err();
    assert!(more.contains("End your turn"), "{more}");
    trial.end_turn();
    assert_eq!(trial.next(), None, "it is to be decided on first");

    // What the user says now is about this stage.
    trial.update(|this, cx| {
        assert!(this.has_proposal());
        say(this, "GND as well", cx);
        assert_eq!(this.assistant.talk.plan().unwrap().current(), Some(0));
        assert!(matches!(this.assistant.talk.items.last().unwrap().what, What::Plan(_)));
    });
    trial.reader.call(UNROUTE, &json!({ "nets": "GND" })).unwrap();
    trial.call("finish_stage", json!({})).unwrap();
    trial.end_turn();
    trial.update(|this, cx| this.accept_proposal(cx));
    assert_eq!(trial.stands(), [Stands::Accepted, Stands::Open, Stands::Open]);
    trial.cx.run_until_parked();
    trial.update(|this, _| {
        let words = this.now_in_words();
        assert!(
            words.contains("accepted your draft") && !words.contains("has changed"),
            "{words}"
        );
    });
    assert_eq!(trial.next().as_deref(), Some("Placement"));
}

#[gpui::test]
fn a_rejected_stage_is_done_again_once_the_user_has_said_how(cx: &mut TestAppContext) {
    let mut trial = Trial::new(cx);
    trial.call("set_plan", three_stages()).unwrap();
    trial.reader.call(UNROUTE, &json!({ "nets": "VDD" })).unwrap();
    trial.call("finish_stage", json!({})).unwrap();
    trial.end_turn();
    trial.update(|this, cx| this.reject_proposal(cx));
    assert_eq!(trial.stands(), [Stands::Open; 3]);
    assert_eq!(trial.next(), None);
    trial.update(|this, cx| {
        assert_eq!(this.box_hint(), "What should be different?");
        say(this, "Leave VDD", cx);
    });
    trial.end_turn();
    assert_eq!(trial.next().as_deref(), Some("Circuit"));
}

#[gpui::test]
fn without_stops_all_stages_come_as_one_proposal(cx: &mut TestAppContext) {
    let mut trial = Trial::new(cx);
    trial.update(|this, cx| this.set_stops(false, cx));
    trial.call("set_plan", three_stages()).unwrap();
    for net in ["VDD", "GND"] {
        trial.reader.call(UNROUTE, &json!({ "nets": net })).unwrap();
        let said = trial.call("finish_stage", json!({})).unwrap();
        assert!(said.starts_with("Go on with "), "{said}");
    }
    assert!(
        trial
            .call("finish_stage", json!({}))
            .unwrap()
            .contains("the last stage")
    );
    trial.end_turn();
    trial.update(|this, cx| this.accept_proposal(cx));
    assert_eq!(trial.stands(), [Stands::Accepted; 3]);
    // The next plan is another one.
    trial.update(|this, cx| say(this, "Now another", cx));
    assert!(
        trial
            .call("set_plan", json!({ "stages": [{ "title": "Checks" }] }))
            .is_err()
    );
}

#[gpui::test]
fn a_stage_that_changes_nothing_needs_no_accepting(cx: &mut TestAppContext) {
    let mut trial = Trial::new(cx);
    trial.call("set_plan", three_stages()).unwrap();
    trial.call("finish_stage", json!({})).unwrap();
    trial.end_turn();
    assert_eq!(trial.stands()[0], Stands::Accepted);
    assert_eq!(trial.next().as_deref(), Some("Placement"));
}

#[gpui::test]
fn what_is_said_about_a_proposal_is_held_against_the_design_before_it(cx: &mut TestAppContext) {
    let mut trial = Trial::new(cx);
    let parts = trial.update(|this, _| {
        this.assistant.asked_about = Some(this.design.clone());
        this.design.facts.symbols.len()
    });
    trial
        .reader
        .call("remove_from_sheet", &json!({ "parts": ["R1"] }))
        .unwrap();
    trial.end_turn();
    trial.update(|this, cx| {
        assert_eq!(this.design.facts.symbols.len(), parts - 1);
        assert!(this.is_trying() && this.update_offer(cx).is_none());
        this.withdraw_proposal(cx);
        // The lists haven't caught up yet.
        assert_eq!(this.design.facts.symbols.len(), parts - 1);
        assert!(!this.now_in_words().contains("has changed"));
        this.renew_known();
        let known = this.assistant.known().unwrap();
        assert!(!known.is_stopped());
        assert_eq!(known.state().checks.design().facts.symbols.len(), parts);
    });
}
