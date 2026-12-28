use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use ecad_assist::{Event, Failure, Kind, Standing};
use gpui::{Context, Entity, Focusable, TestAppContext, VisualTestContext};

use super::*;
use crate::{
    assistant::{
        Account,
        asking::Heard,
        conversation::{Answerer, Item, Plan, Question, Questions, Stage, Stands, State, Talk, What},
        documents::Source,
        tools::{Step, tool},
    },
    example,
    workspace::tests::open,
};

/// A window with a project and a folder of its own to keep conversations in, which goes afterwards.
struct Trial {
    root: PathBuf,
}

impl Trial {
    fn open<'a>(name: &str, cx: &'a mut TestAppContext) -> (Self, Entity<Workspace>, &'a mut VisualTestContext) {
        let root = std::env::temp_dir().join(format!("ecad-talks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (view, cx) = open(example::design(), cx);
        view.update(cx, |this, cx| {
            this.switch_assistant(cx);
            this.assistant.account = Account::Stands(Standing::SignedIn("/nowhere/claude".into()));
            this.file = Some(root.join("board.kicad_pro"));
            this.assistant.kept = Keeping::new(Some(root.join("kept")));
        });
        (Self { root }, view, cx)
    }

    /// The titles of what is on disk.
    fn titles(&self) -> Vec<String> {
        let project = project_file::beside(&self.root.join("board.kicad_pcb"));
        let all = file::list(&self.root.join("kept"), &project);
        all.into_iter().map(|entry| entry.title).collect()
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A question with a step and an answer. Nobody is there who would answer by itself.
fn talk_about(this: &mut Workspace, words: &str, cx: &mut Context<Workspace>) {
    let now = cx.background_executor().now();
    this.assistant
        .talk
        .say(words.to_owned(), Some("U1".to_owned()), words.to_owned(), now);
    let mut hear = |heard| this.hear_from_agent(heard, cx);
    let step = Step::begun(&tool("overview"), &serde_json::json!({}));
    hear(Heard::Step(step.clone(), State::Running));
    hear(Heard::Step(step, State::Done));
    hear(Heard::Agent(Event::Words("Two **parts**.".to_owned())));
    hear(Heard::Agent(Event::Done { is_stopped: false }));
}

#[gpui::test]
fn a_conversation_is_kept_listed_opened_and_deleted(cx: &mut TestAppContext) {
    let (trial, view, cx) = Trial::open("round", cx);
    let source = || Source {
        name: "AMP4 datasheet".to_owned(),
        of: "https://example.org/a".to_owned(),
    };
    view.update(cx, |this, cx| {
        this.assistant.documents.bring_back(vec![source()]);
        talk_about(this, "How many\nparts?", cx);
        this.assistant.kept.session = Some("7".to_owned());
        // Going over to a new one mustn't lose what is still being written.
        this.forget_assistant(false);
    });
    cx.run_until_parked();
    assert_eq!(trial.titles(), ["How many parts?"]);

    view.update(cx, |this, cx| this.list_conversations(cx));
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        let list = this.assistant.kept.list.clone().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].by, [Answerer::default()]);
        this.open_conversation(list[0].folder.clone(), window, cx);
        let items = &this.assistant.talk.items;
        assert!(items.iter().all(|item| item.state == State::Done));
        assert!(matches!(&items[0].what, What::Message(m) if m.words == "How many\nparts?" && m.about.is_some()));
        assert!(matches!(&items[1].what, What::PastStep { words, .. } if words == "Read the design"));
        assert!(matches!(&items[2].what, What::Answer(text) if text.text == "Two **parts**."));
        assert_eq!(this.assistant.documents.sources(), [source()]);
        assert!(!this.assistant.talk.is_busy());
        assert!(this.inputs.ask.read(cx).focus_handle(cx).is_focused(window));
        this.delete_conversation(list[0].folder.clone(), cx);
    });
    // Claude Code isn't there to delete its copy, which takes nothing away from deleting ours.
    cx.run_until_parked();
    assert!(trial.titles().is_empty());
}

#[gpui::test]
fn it_goes_on_with_the_session_it_was_kept_with(cx: &mut TestAppContext) {
    let (trial, view, cx) = Trial::open("session", cx);
    view.update(cx, |this, cx| {
        let first = this.assistant.kept.session(Kind::Claude).unwrap();
        assert!(!first.is_old && first.folder.starts_with(&trial.root));
        talk_about(this, "Why?", cx);
        let next = this.assistant.kept.session(Kind::Claude).unwrap();
        assert_eq!((&next.id, next.is_old, &next.folder), (&first.id, true, &first.folder));
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        let first = this.assistant.kept.session(Kind::Claude).unwrap();
        this.forget_assistant(false);
        assert!(
            !this.assistant.kept.has_session(),
            "a new conversation has a session of its own"
        );
        this.open_conversation(first.folder, window, cx);
        assert_eq!(this.assistant.kept.session(Kind::Claude).unwrap().id, first.id);
        // Claude Code has thrown it away meanwhile, so the question is asked again from the start.
        let now = cx.background_executor().now();
        this.assistant
            .talk
            .say("And now?".to_owned(), None, "1".to_owned(), now);
        this.hear_from_agent(Heard::Agent(Event::Failed(Failure::Forgotten)), cx);
        let items = &this.assistant.talk.items;
        let asked = items
            .iter()
            .filter(|item| matches!(&item.what, What::Message(m) if m.words == "And now?"));
        assert_eq!(asked.count(), 1);
        assert_ne!(this.assistant.kept.session(Kind::Claude).unwrap().id, first.id);
    });
}

/// The log is written by a thread of its own, so what is to be in the file, or gone from it, is waited for.
fn holds(file: &Path, words: &str) -> bool {
    let holds = |text: Vec<u8>| text.windows(words.len()).any(|part| part == words.as_bytes());
    std::fs::read(file).is_ok_and(holds)
}

fn wait_until(is_so: impl Fn() -> bool) {
    let began = Instant::now();
    while !is_so() {
        assert!(began.elapsed() < Duration::from_secs(10), "It never came to that.");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[gpui::test]
fn a_log_is_written_only_when_wanted_and_goes_with_its_conversation(cx: &mut TestAppContext) {
    let (trial, view, cx) = Trial::open("log", cx);
    let file = trial.root.join("log.db");
    let note = |this: &mut Workspace, words: &str| {
        let log = this.log(|why| panic!("{why}"));
        log.iter().for_each(|log| log.note(words));
        log.is_some()
    };
    let folder = view.update(cx, |this, _| {
        this.assistant.kept.log = Some(file.clone());
        assert!(!note(this, "Not wanted"));
        this.settings.assistant_log = true;
        assert!(note(this, "Accepted 3 changes"));
        this.assistant.kept.folder.clone().unwrap()
    });
    wait_until(|| holds(&file, "Accepted 3 changes"));
    assert!(!holds(&file, "Not wanted"));
    // It goes also when nothing is written any more.
    view.update(cx, |this, cx| {
        this.settings.assistant_log = false;
        this.delete_conversation(folder, cx);
    });
    cx.run_until_parked();
    wait_until(|| !holds(&file, "Accepted 3 changes"));
    view.update(cx, |this, cx| {
        this.settings.assistant_log = true;
        this.keep_private(true, cx);
        assert!(!note(this, "Private"));
    });
}

#[gpui::test]
fn a_private_project_keeps_none(cx: &mut TestAppContext) {
    let (trial, view, cx) = Trial::open("private", cx);
    view.update(cx, |this, cx| talk_about(this, "Why?", cx));
    cx.run_until_parked();
    assert_eq!(trial.titles().len(), 1);
    view.update(cx, |this, cx| {
        // This one is still being written when the project becomes private.
        talk_about(this, "And now?", cx);
        this.keep_private(true, cx);
    });
    cx.run_until_parked();
    assert!(trial.titles().is_empty());
    view.update(cx, |this, cx| talk_about(this, "Why?", cx));
    cx.run_until_parked();
    assert!(trial.titles().is_empty());
}

#[test]
fn an_answer_that_was_cut_off_reads_as_stopped() {
    let now = Instant::now();
    let mut talk = Talk::default();
    assert_eq!(Kept::of(&talk, "a".into(), None, now), None, "nothing has been said");
    talk.say("Why?".to_owned(), None, "1".to_owned(), now);
    talk.say("And?".to_owned(), None, "2".to_owned(), now);
    talk.answer("Because", now + Duration::from_secs(1));
    let kept = Kept::of(&talk, "a".into(), None, now + Duration::from_secs(9)).unwrap();
    let text = serde_json::to_string(&kept).unwrap();
    let read: Kept = serde_json::from_str(&text).unwrap();
    assert_eq!(read, kept);
    let again = read.into_talk(now);
    assert!(again.items.iter().all(|item| item.state == State::Stopped));
    assert!(!again.is_busy());
    let took = |item: &Item| matches!(&item.what, What::Message(m) if m.took == Some(Duration::from_secs(9)));
    assert!(took(&again.items[0]));
}

#[test]
fn a_conversation_from_before_answers_were_signed_opens() {
    let old = r#"{"version":1,"project":"a","title":"Why?","changed":0,"session":null,"items":[
        {"state":"done","kind":"message","words":"Why?","about":null,"seconds":2.0,"is_steer":false}]}"#;
    let talk = serde_json::from_str::<Kept>(old).unwrap().into_talk(Instant::now());
    assert!(matches!(&talk.items[0].what, What::Message(message) if message.by.is_none()));
}

#[test]
fn a_plan_and_answers_are_kept_and_what_was_only_drafted_is_open_again() {
    let now = Instant::now();
    let mut talk = Talk::default();
    talk.say("Build it".to_owned(), None, "1".to_owned(), now);
    let stages = ["Circuit", "Placement", "Routing"];
    let stages = stages.map(|title| Stage::new(title.to_owned(), vec!["12 V".to_owned()]));
    talk.begin_plan(Plan::of(stages.to_vec()), now);
    let plan = talk.plan_mut().unwrap();
    plan.finish(None, vec![], true, now + Duration::from_secs(3)).unwrap();
    plan.decide(true);
    plan.finish(None, vec![], true, now + Duration::from_secs(5)).unwrap();
    let question = |asks: &str| Question {
        asks: asks.to_owned(),
        choices: vec![],
    };
    let (reply, _answer) = std::sync::mpsc::channel();
    talk.ask(
        Questions::new(vec![question("Which size?"), question("Why?")], reply),
        now,
    );
    talk.answer_question("50 mm".to_owned(), now);

    let kept = Kept::of(&talk, "a".into(), None, now + Duration::from_secs(5)).unwrap();
    let read: Kept = serde_json::from_str(&serde_json::to_string(&kept).unwrap()).unwrap();
    let again = read.into_talk(now);
    let stages = &again.plan().unwrap().stages;
    let stands: Vec<_> = stages
        .iter()
        .map(|stage| (stage.stands, stage.took.as_secs()))
        .collect();
    assert_eq!(stands, [(Stands::Accepted, 3), (Stands::Open, 2), (Stands::Open, 0)]);
    assert_eq!(stages[0].settled, ["12 V"]);
    assert!(again.open_questions().is_none());
    let What::Questions(questions) = &again.items[2].what else {
        panic!("no questions");
    };
    assert_eq!(questions.in_words(), "Which size? 50 mm\nWhy? no answer");
}

#[gpui::test]
fn an_answer_is_kept_as_far_as_it_was_given(cx: &mut TestAppContext) {
    let (trial, view, cx) = Trial::open("half", cx);
    view.update(cx, |this, cx| {
        let now = cx.background_executor().now();
        this.assistant.talk.say("Why?".to_owned(), None, "1".to_owned(), now);
        this.keep_time(cx);
        this.hear_from_agent(Heard::Agent(Event::Words("Because".to_owned())), cx);
        this.hear_from_agent(Heard::Agent(Event::Words(" of C1.".to_owned())), cx);
    });
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    let folder = std::fs::read_dir(trial.root.join("kept"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let talk = Kept::read(&folder).unwrap().into_talk(Instant::now());
    assert!(matches!(&talk.items[1].what, What::Answer(text) if text.text == "Because of C1."));
}

#[test]
fn what_is_not_ours_is_left_out_of_the_list() {
    let root = std::env::temp_dir().join(format!("ecad-talks-odd-{}", std::process::id()));
    for (name, text) in [
        ("damaged", "{ not whole"),
        (
            "newer",
            r#"{"version": 99, "project": "a", "title": "x", "changed": 1, "session": null, "items": []}"#,
        ),
        (
            "other",
            r#"{"version": 1, "project": "b", "title": "x", "changed": 1, "session": null, "items": []}"#,
        ),
        (
            "old",
            r#"{"version": 1, "project": "a", "title": "old", "changed": 1, "session": null, "items": []}"#,
        ),
        (
            "new",
            r#"{"version": 1, "project": "a", "title": "new", "changed": 2, "session": null, "items": []}"#,
        ),
    ] {
        std::fs::create_dir_all(root.join(name)).unwrap();
        std::fs::write(root.join(name).join("conversation.json"), text).unwrap();
    }
    let found = file::list(&root, "a".as_ref());
    let titles: Vec<_> = found.iter().map(|entry| entry.title.as_str()).collect();
    assert_eq!(titles, ["new", "old"]);
    assert!(root.join("damaged").exists());
    std::fs::remove_dir_all(root).unwrap();
}

/// With a program that says that it knows nothing of the conversation and ends, as Claude Code does.
#[cfg(unix)]
#[gpui::test]
fn what_claude_code_has_forgotten_is_told_again(cx: &mut TestAppContext) {
    const PROGRAM: &str = r#"#!/bin/sh
case "$*" in *--resume*)
    echo '{"type":"result","is_error":true,"startup_failure_reason":"resume_target_not_found","errors":["No conversation"]}'
    echo 'No conversation' >&2
    exit 1;;
esac
cat > asked.txt
"#;
    cx.executor().allow_parking();
    let (trial, view, cx) = Trial::open("forgotten", cx);
    let program = trial.root.join("claude");
    // The shell writes it: a program that another test starts meanwhile would hold our open file, and Linux refuses to
    // start what is still open for writing.
    let write = ["-c", r#"printf '%s' "$1" > "$0" && chmod 755 "$0""#];
    let mut shell = std::process::Command::new("/bin/sh");
    assert!(shell.args(write).arg(&program).arg(PROGRAM).status().unwrap().success());
    let folder = view.update(cx, |this, cx| {
        this.assistant.account = Account::Stands(Standing::SignedIn(program));
        talk_about(this, "How many parts?", cx);
        this.assistant.kept.session = Some("gone".to_owned());
        this.ask_words("And nets?".to_owned(), cx);
        this.assistant.kept.folder.clone().unwrap()
    });
    let asked = || std::fs::read_to_string(folder.join("asked.txt")).unwrap_or_default();
    // It has ended by the time its first words are read, so that both come at once.
    std::thread::sleep(Duration::from_millis(500));
    for _ in 0..500 {
        cx.run_until_parked();
        if asked().contains("And nets?") {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(asked().contains("User: How many parts?") && asked().contains("And nets?"));
    // The end of the first program is no news any more.
    std::thread::sleep(Duration::from_millis(200));
    cx.run_until_parked();
    view.update(cx, |this, _| {
        let is_failure = |item: &Item| matches!(item.what, What::Failure(..));
        assert!(!this.assistant.talk.items.iter().any(is_failure));
        assert!(this.assistant.agent.is_some() && this.assistant.talk.is_busy());
        this.assistant.agent = None;
    });
}
