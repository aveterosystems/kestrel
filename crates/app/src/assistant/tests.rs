//! Tests of the conversation, of keeping a project private, and of switching the assistant off.

use std::{path::PathBuf, sync::Arc, time::Duration};

use ecad_assist::{Event, Failure, Standing, Tools};
use gpui::{Context, Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::{
    Account,
    asking::Heard,
    conversation::{State, What},
    tools::{Reader, Step, tool},
};
use crate::{
    commands::COMMANDS,
    example,
    layout::Panel,
    workspace::{Selection, Workspace, tests::open},
};

impl Workspace {
    /// Spares a test asking the real program of this computer.
    pub(crate) fn assistant_is_signed_in(&mut self) {
        self.assistant.account = Account::Stands(Standing::SignedIn(PathBuf::from("/nowhere/claude")));
    }
}

pub(super) fn talk(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |this, cx| {
        this.switch_assistant(cx);
        this.assistant_is_signed_in();
        this.file = Some(PathBuf::from("/nowhere/board.kicad_pro"));
    });
    (view, cx)
}

fn said(this: &Workspace) -> Vec<String> {
    let one = |what: &What| match what {
        What::Message(message) => format!("You: {}{}", message.words, message.about.as_ref().map_or("", |_| " +")),
        What::Answer(text) => format!("Answer: {}", text.text),
        What::Thought(text) => format!("Thought: {}", text.text),
        What::Step(step) => format!("Step: {}", step.told(State::Done)),
        What::Notice(words) => format!("Notice: {words}"),
        What::Questions(questions) => format!("Asked: {}", questions.in_words()),
        What::Plan(plan) => plan.in_words(),
        What::PastStep { words, .. } => format!("Step: {words}"),
        What::Failure(_, why) => format!("Failure: {why:?}"),
        What::PastFailure(words) => format!("Failure: {words}"),
    };
    this.assistant.talk.items.iter().map(|item| one(&item.what)).collect()
}

/// Something is asked, as far as the panel goes. Nobody is there to answer.
pub(super) fn ask(this: &mut Workspace, words: &str, cx: &mut Context<Workspace>) {
    let now = cx.background_executor().now();
    this.assistant.talk.say(words.to_owned(), None, words.to_owned(), now);
    this.keep_time(cx);
}

fn hear(view: &Entity<Workspace>, cx: &mut VisualTestContext, event: Event) {
    view.update(cx, |this, cx| this.hear_from_agent(Heard::Agent(event), cx));
}

#[gpui::test]
fn an_answer_is_shown_a_paragraph_at_a_time(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    view.update(cx, |this, cx| ask(this, "Why?", cx));
    let words = |text: &str| Event::Words(text.to_owned());
    let shown = |cx: &mut VisualTestContext| {
        view.update(cx, |this, _| match &this.assistant.talk.items[1].what {
            What::Answer(text) => text.words.text.clone(),
            _ => panic!("no answer"),
        })
    };
    hear(&view, cx, words("U1 is far off."));
    assert_eq!(shown(cx), "");
    hear(&view, cx, Event::Paragraph);
    assert_eq!(shown(cx), "U1 is far off.\n\n");
    hear(&view, cx, words("So move"));
    cx.executor().advance_clock(Duration::from_millis(500));
    assert_eq!(shown(cx), "U1 is far off.\n\n");
    cx.executor().advance_clock(Duration::from_millis(500));
    assert_eq!(shown(cx), "U1 is far off.\n\nSo move", "after a silence");
    hear(&view, cx, words(" it."));
    hear(&view, cx, Event::Done { is_stopped: false });
    view.update(cx, |this, _| {
        assert_eq!(said(this), ["You: Why?", "Answer: U1 is far off.\n\nSo move it."]);
        assert!(!this.assistant.talk.is_busy());
    });
}

#[gpui::test]
fn one_that_does_not_stop_is_ended_after_ten_seconds(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    view.update(cx, |this, cx| {
        ask(this, "Why?", cx);
        this.stop_assistant(cx);
        this.stop_assistant(cx);
        assert!(this.assistant.talk.is_stopping());
    });
    cx.executor().advance_clock(Duration::from_secs(9));
    view.update(cx, |this, _| assert!(this.assistant.talk.is_busy()));
    cx.executor().advance_clock(Duration::from_secs(2));
    view.update(cx, |this, _| {
        assert!(!this.assistant.talk.is_busy());
        assert_eq!(this.assistant.talk.items[0].state, State::Stopped);
        assert!(said(this)[1].starts_with("Notice: Claude Code didn't stop"));
    });
}

#[gpui::test]
fn a_step_that_ends_after_all_was_stopped_is_left_out(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    view.update(cx, |this, cx| ask(this, "Why?", cx));
    let step = Step::begun(&tool("overview"), &serde_json::json!({}));
    view.update(cx, |this, cx| {
        this.hear_from_agent(Heard::Step(step.clone(), State::Running), cx);
        this.stop_assistant(cx);
        this.hear_from_agent(Heard::Agent(Event::Done { is_stopped: true }), cx);
        this.hear_from_agent(Heard::Step(step, State::Done), cx);
        assert_eq!(this.assistant.talk.items[1].state, State::Stopped);
    });
}

#[gpui::test]
fn a_question_without_claude_code_says_so(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    view.update(cx, |this, cx| {
        let u1 = this.design.facts.part_of["U1"];
        this.select(Selection::Parts(vec![u1]), false, cx);
        this.ask_words("Why?".to_owned(), cx);
        let said = said(this);
        assert_eq!(said[0], "You: Why? +");
        assert_eq!(said[1], "Failure: Missing");
        assert!(!this.assistant.talk.is_busy());
        assert!(!this.can_ask(), "it is to be installed first");
        this.assistant.account = Account::Unknown;
        // What is selected can be left out, until something else is.
        this.assistant.left_out = Some(this.selection.clone());
        assert_eq!(this.asked_with(), None);
        this.select(Selection::Nothing, false, cx);
        this.select(Selection::Net(this.design.facts.net_list[0]), false, cx);
        assert!(this.asked_with().is_some());
    });
}

#[gpui::test]
fn signing_out_keeps_the_question(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    view.update(cx, |this, cx| {
        ask(this, "Why?", cx);
        this.hear_from_agent(Heard::Agent(Event::Failed(Failure::SignedOut)), cx);
        assert!(matches!(
            this.assistant.account,
            Account::Stands(Standing::SignedOut(_))
        ));
        assert!(!this.can_ask());
        assert_eq!(said(this), ["You: Why?", "Failure: SignedOut"]);
        assert_eq!(this.assistant.talk.items[0].state, State::Failed);
    });
}

#[gpui::test]
fn it_can_be_asked_when_its_account_could_not_be_checked(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    view.update(cx, |this, _| {
        let program = PathBuf::from("/nowhere/claude");
        this.assistant.account = Account::Stands(Standing::Unsure(program, "Too slow.".to_owned()));
        assert!(this.can_ask());
        let program = PathBuf::from("/nowhere/claude");
        let old = |text: &str| text.to_owned();
        this.assistant.account = Account::Stands(Standing::TooOld {
            program,
            has: old("2.1.100"),
            needs: old("2.1.280"),
        });
        assert!(!this.can_ask());
    });
}

#[gpui::test]
fn a_question_that_failed_is_asked_again_in_its_place(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    view.update(cx, |this, cx| {
        ask(this, "Why?", cx);
        this.hear_from_agent(Heard::Agent(Event::Failed(Failure::Offline)), cx);
        assert_eq!(said(this), ["You: Why?", "Failure: Offline"]);
        this.ask_the_last_again(cx);
        // There is no program, which the second try says.
        assert_eq!(said(this), ["You: Why?", "Failure: Missing"]);
    });
}

#[gpui::test]
fn a_private_project_stays_private(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    let dir = std::env::temp_dir().join(format!("ecad-private-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    view.update(cx, |this, cx| {
        this.file = Some(dir.join("board.kicad_pro"));
        assert!(this.can_ask());
        this.keep_private(true, cx);
        assert!(!this.can_ask());
        // It is read from the project when it is opened again.
        this.assistant.is_private = false;
        this.forget_assistant(false);
        assert!(this.assistant.is_private);
        this.keep_private(false, cx);
        assert!(this.can_ask());
        this.forget_assistant(false);
        assert!(this.can_ask());
    });
    std::fs::remove_dir_all(dir).unwrap();
}

#[gpui::test]
fn switched_off_it_is_nowhere_and_it_starts_so(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update_in(cx, |this, window, cx| {
        assert!(!this.settings.assistant && !this.can_ask());
        this.switch_assistant(cx);
        assert!(this.settings.layout.is_seen(Panel::Assistant));
        let ours = |this: &Workspace| COMMANDS.iter().filter(|c| this.has_command(c.id)).count();
        let all = ours(this);
        this.open_assistant(window, cx);
        assert!(this.settings.layout.is_seen(Panel::Assistant));
        this.switch_assistant(cx);
        // Only the way to switch it on is left.
        assert!(ours(this) == all - 1 && this.has_command("ask"));
        assert!(!this.settings.layout.is_on(Panel::Assistant));
        assert!(matches!(this.assistant.account, Account::Unknown) && this.assistant.agent.is_none());
        // Another layout doesn't bring it back.
        this.run("panel-assistant", window, cx);
        assert!(!this.settings.layout.is_on(Panel::Assistant));
        this.switch_assistant(cx);
        assert!(this.settings.layout.is_on(Panel::Assistant));
    });
}

#[gpui::test]
fn a_draft_is_put_before_the_user_when_the_answer_is_over(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    let design = view.update(cx, |this, cx| {
        let known = Arc::new(this.known());
        *this.assistant.known.lock().unwrap() = Some(known);
        ask(this, "Unroute VDD", cx);
        let reader = Reader::alone(this.assistant.known.clone(), this.assistant.bench.clone());
        reader.call("unroute", &json!({ "nets": "VDD" })).unwrap();
        assert!(!this.has_proposal());
        this.hear_from_agent(Heard::Agent(Event::Done { is_stopped: false }), cx);
        assert!(this.has_proposal());
        this.design.clone()
    });
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        this.accept_proposal(cx);
        assert_eq!(said(this), ["You: Unroute VDD", "Notice: 1 change accepted"]);
        assert!(this.now_in_words().contains("accepted your draft"));
        assert!(!Arc::ptr_eq(&design, &this.design) && !this.has_proposal());
        // The next answer begins without a draft.
        ask(this, "Thanks", cx);
        this.hear_from_agent(Heard::Agent(Event::Done { is_stopped: false }), cx);
        assert!(!this.has_proposal());
    });
}

#[gpui::test]
fn looking_at_the_start_page_changes_nothing(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update_in(cx, |this, window, cx| {
        this.file = Some(PathBuf::from("/nowhere/board.kicad_pro"));
        // The side it stands on is closed, and is to be closed again afterwards.
        this.settings.layout.off = [true; 3];
        let before = this.settings.clone();
        this.run("ask", window, cx);
        this.run("ask", window, cx);
        assert!(this.settings.layout.is_seen(Panel::Assistant) && !this.settings.assistant);
        // Even with everything in place nothing can be asked yet.
        this.assistant.account = Account::Stands(Standing::SignedIn(PathBuf::from("/nowhere/claude")));
        assert!(!this.can_ask() && !this.has_command("panel-assistant"));
        this.change_layout(cx, |layout| layout.show(Panel::Assistant, false));
        assert_eq!(this.settings, before);

        // What was arranged meanwhile stays.
        this.run("ask", window, cx);
        this.change_layout(cx, |layout| layout.show(Panel::Props, false));
        this.change_layout(cx, |layout| layout.show(Panel::Assistant, false));
        assert!(!this.settings.layout.assistant && !this.settings.layout.is_on(Panel::Props));

        // From the page it is switched on, and keeps what was found out.
        this.run("ask", window, cx);
        this.assistant.account = Account::Stands(Standing::SignedIn(PathBuf::from("/nowhere/claude")));
        this.switch_assistant(cx);
        assert!(this.can_ask() && this.settings.layout.is_seen(Panel::Assistant));
    });
}

#[gpui::test]
fn what_is_typed_right_after_opening_it_goes_into_the_box(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    view.update_in(cx, |this, window, cx| {
        // It isn't known yet whether Claude Code is there, and the board has a shortcut on each of these letters.
        let _task = gpui::Task::ready(());
        this.assistant.account = Account::Looking { _task };
        this.run("ask", window, cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("x v enter");
    view.update_in(cx, |this, window, cx| {
        // A made-up Enter also types a line break, which a real one doesn't.
        assert_eq!((this.tool, this.inputs.ask.read(cx).value().trim()), ("select", "xv"));
        assert!(said(this).is_empty() && this.assistant.asks_when_ready);
        // Enter was pressed, so it is asked as soon as it can be.
        this.assistant.account = Account::Stands(Standing::SignedIn(PathBuf::from("/nowhere/claude")));
        cx.notify();
        window.refresh();
    });
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert_eq!(said(this)[0], "You: xv");
        assert_eq!(this.inputs.ask.read(cx).value().as_ref(), "");
    });
}

#[gpui::test]
fn letters_on_the_start_page_do_not_work_the_drawing(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update_in(cx, |this, window, cx| this.run("ask", window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("x v");
    view.update_in(cx, |this, window, _| {
        assert_eq!(this.tool, "select");
        assert!(!this.settings.assistant && this.assistant_focus.is_focused(window));
    });
    cx.simulate_keystrokes("escape");
    view.update_in(cx, |this, window, _| assert!(this.focus.is_focused(window)));
}
