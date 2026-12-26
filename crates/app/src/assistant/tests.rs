//! Tests of the conversation, of keeping a project private, and of switching the assistant off.

use std::path::PathBuf;

use ecad_assist::Event;
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{Account, Said, asking::Heard, tools::Step};
use crate::{
    commands::COMMANDS,
    example,
    layout::Panel,
    workspace::{Selection, Workspace, tests::open},
};

fn talk(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |this, cx| {
        this.switch_assistant(cx);
        this.assistant.account = Account::SignedIn(PathBuf::from("/nowhere/claude"));
        this.file = Some(PathBuf::from("/nowhere/board.kicad_pro"));
    });
    (view, cx)
}

fn said(this: &Workspace) -> Vec<String> {
    let one = |said: &Said| match said {
        Said::You { words, about } => format!("You: {words}{}", about.as_ref().map_or("", |_| " +")),
        Said::Answer(words) => format!("Answer: {}", words.text),
        Said::Step(step) => format!("Step: {}", step.words),
        Said::Stopped => "Stopped".to_owned(),
        Said::Note(words) => format!("Note: {words}"),
    };
    this.assistant.talk.iter().map(one).collect()
}

fn words(text: &str) -> Heard {
    Heard::Agent(Event::Words(text.to_owned()))
}

#[gpui::test]
fn an_answer_is_put_together_as_it_comes(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    view.update(cx, |this, _| {
        let talk = &mut this.assistant;
        for heard in [
            words("U1 is "),
            words("far off."),
            Heard::Agent(Event::Paragraph),
            words("So move it."),
        ] {
            talk.hear(heard);
        }
        assert!(talk.is_busy);
        talk.hear(Heard::Agent(Event::Done));
        assert!(!talk.is_busy);
        assert_eq!(said(this), ["Answer: U1 is far off.\n\nSo move it."]);
    });
}

#[gpui::test]
fn a_step_that_was_stopped_goes(cx: &mut TestAppContext) {
    let (view, cx) = talk(cx);
    view.update(cx, |this, _| {
        let step = Step::begun("overview", &serde_json::json!({}));
        this.assistant.hear(Heard::Step(step.clone()));
        assert_eq!(said(this), ["Step: Reading the design"]);
        this.assistant.hear(Heard::Agent(Event::Done));
        // Its end comes only after the answer was stopped.
        this.assistant.hear(Heard::Step(step.ended(None)));
        assert!(said(this).is_empty() && !this.assistant.is_busy);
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
        assert!(said[1].starts_with("Note: Couldn't start Claude Code"), "{said:?}");
        assert!(!this.assistant.is_busy);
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
    view.update(cx, |this, _| {
        let words = "Why?".to_owned();
        this.assistant.talk.push(Said::You { words, about: None });
        this.assistant.hear(Heard::Agent(Event::SignedOut));
        assert!(matches!(this.assistant.account, Account::SignedOut(_)));
        assert!(!this.can_ask());
        assert_eq!(said(this), ["You: Why?"]);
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
        assert!(!this.settings.assistant && !this.has_command("ask"));
        this.switch_assistant(cx);
        assert!(this.settings.layout.is_seen(Panel::Assistant));
        let ours = |this: &Workspace| COMMANDS.iter().filter(|c| this.has_command(c.id)).count();
        let all = ours(this);
        this.open_assistant(window, cx);
        assert!(this.settings.layout.is_seen(Panel::Assistant));
        this.switch_assistant(cx);
        assert_eq!(ours(this), all - 2);
        assert!(!this.settings.layout.is_on(Panel::Assistant));
        assert!(matches!(this.assistant.account, Account::Unknown) && this.assistant.agent.is_none());
        // Neither a shortcut nor another layout brings it back.
        this.run("ask", window, cx);
        this.run("panel-assistant", window, cx);
        assert!(!this.settings.layout.is_on(Panel::Assistant));
        this.switch_assistant(cx);
        assert!(this.settings.layout.is_on(Panel::Assistant));
    });
}
