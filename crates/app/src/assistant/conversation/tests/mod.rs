//! Tests of the rows: what is seen of the messages and the work on them. `work`: what folds of that, and when; `plan`:
//! the plan above it, and the clock while it waits for the user.

mod plan;
mod work;

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use serde_json::json;

use super::{
    Answerer, Item, Message, State, Talk, What,
    rows::{Row, rows},
    thought::headline,
    work::{Live, Work, lasted},
};
use crate::assistant::tools::{Step, tool};
use ecad_assist::{Failure, Kind, Phase};

struct Try {
    talk: Talk,
    start: Instant,
    seconds: u64,
    open: HashSet<u64>,
}

impl Try {
    fn new() -> Self {
        Self {
            talk: Talk::default(),
            start: Instant::now(),
            seconds: 0,
            open: HashSet::new(),
        }
    }

    fn now(&self) -> Instant {
        self.start + Duration::from_secs(self.seconds)
    }

    fn say(&mut self, words: &str) {
        self.talk.say(words.to_owned(), None, words.to_owned(), self.now());
    }

    fn answer(&mut self, words: &str) {
        self.talk.answer(words, self.now());
    }

    fn step(&mut self, part: &str) -> Step {
        let step = Step::begun(&tool("read_parts"), &json!({ "parts": [part] }));
        self.talk.step(step.clone(), State::Running);
        step
    }

    /// Opens the work on the first message.
    fn unfold(&mut self) {
        self.open.insert(self.talk.items[0].id);
    }

    /// Each row in a word or two, with a line between messages.
    fn seen(&mut self) -> Vec<String> {
        self.talk.release(self.now() + Duration::from_secs(1));
        self.talk.read(|_, _| false, &[]);
        let all = rows(&self.talk, &self.open, self.now());
        all.iter().flatten().flat_map(in_words).collect()
    }
}

fn in_words(row: &Row) -> Vec<String> {
    let one = match row {
        Row::Message(item, message) => said(item, message),
        Row::Handover { from, to, .. } => format!("- {} to {}", from.name(), to.name()),
        Row::Plan(item) => told(item),
        Row::Work(work) => return work_in_words(work),
    };
    vec![one]
}

fn said(item: &Item, message: &Message) -> String {
    let note = match item.state {
        State::Waiting => " (waiting)",
        State::Stopped if message.began.is_none() => " (not read)",
        _ if message.is_steer => " (read at work)",
        _ => "",
    };
    format!("> {}{note}", message.words)
}

/// What can be seen of the work. What is still under way ends in dots.
fn work_in_words(work: &Work) -> Vec<String> {
    let head = work.head.iter().map(|head| {
        let mark = match head.is_open {
            None => "",
            Some(false) => " ›",
            Some(true) => " ⌄",
        };
        format!("{}{mark}", head.words)
    });
    let mut out: Vec<String> = head.collect();
    for part in &work.parts {
        if part.is_counted {
            out.push(format!("{} earlier steps", part.items.len()));
        }
        out.extend(part.items.iter().filter(|_| part.is_shown).map(|item| told(item)));
    }
    out.extend(work.beside.iter().map(|item| told(item)));
    out.extend(work.live.iter().map(|live| match live {
        Live::Stopping => "* stopping".to_owned(),
        Live::Preparing(words) => format!("* {words}"),
        Live::Asking => "* asking".to_owned(),
        Live::Writing => "* writing".to_owned(),
        Live::Phase(phase) => format!("* {phase:?}"),
    }));
    out
}

fn told(item: &Item) -> String {
    match &item.what {
        What::Message(message) => said(item, message),
        What::Answer(text) => text.words.text.clone(),
        What::Thought(text) => format!("thought {}", headline(&text.text).unwrap_or_default()),
        What::Step(step) if item.state == State::Running => format!("{}…", step.told(item.state)),
        What::Step(step) => step.told(item.state),
        What::Questions(questions) => format!("? {}", questions.in_words()),
        What::Plan(plan) => plan.in_words(),
        What::Notice(words) => format!("! {words}"),
        What::Failure(_, why) => format!("! {why:?}"),
        What::PastStep(past) => past.words.clone(),
        What::PastFailure(words) => format!("! {words}"),
    }
}

#[test]
fn a_message_read_at_work_starts_a_part_of_its_own() {
    let mut all = Try::new();
    all.say("Check it");
    let step = all.step("U1");
    all.say("Only the top");
    let waiting = [
        "> Check it",
        "Working for 0s",
        "Reading U1…",
        "> Only the top (waiting)",
    ];
    assert_eq!(all.seen(), waiting);
    all.seconds = 8;
    all.talk.step(step, State::Done);
    all.talk.taken("Only the top", all.now());
    all.seconds = 10;
    let read = [
        "> Check it",
        "Worked for 8s ›",
        "> Only the top (read at work)",
        "Working for 2s",
        "* Asked",
    ];
    assert_eq!(all.seen(), read);
    all.answer("Fine.");
    all.talk.end(State::Done, all.now());
    assert!(!all.talk.is_busy());
    let read = ["> Only the top (read at work)", "Worked for 2s", "Fine."];
    assert_eq!(all.seen()[2..], read);
}

#[test]
fn a_message_not_read_in_time_is_the_next_question() {
    let mut all = Try::new();
    all.say("One");
    all.answer("1");
    all.say("Two");
    all.talk.end(State::Done, all.now());
    assert!(all.talk.is_busy(), "the second one is still to come");
    all.talk.taken("Two", all.now());
    let seen = ["> One", "Worked for 0s", "1", "> Two", "Working for 0s", "* Asked"];
    assert_eq!(all.seen(), seen);
}

#[test]
fn stopping_keeps_what_there_is_and_says_what_was_not_read() {
    let mut all = Try::new();
    all.say("Check it");
    let done = all.step("U1");
    all.talk.step(done, State::Done);
    let late = all.step("U2");
    all.say("And U3");
    all.talk.run.as_mut().unwrap().stopping = Some(all.now());
    assert_eq!(all.seen()[2..5], ["Read U1", "Reading U2…", "* stopping"]);
    all.seconds = 12;
    all.talk.dropped("And U3", all.now());
    all.talk.end(State::Stopped, all.now());
    // The end of what a tool was still at, and words that were on their way.
    all.talk.step(late, State::Done);
    let now = all.now();
    all.talk.think("**Looking on**\n\nIt is", now);
    all.talk.answer("It is", now);
    all.unfold();
    let seen = [
        "> Check it",
        "Stopped after 12s ⌄",
        "Read U1",
        "Reading U2",
        "> And U3 (not read)",
    ];
    assert_eq!(all.seen(), seen);
    let unread = all.talk.items.last().unwrap().id;
    assert_eq!(all.talk.take_back(unread).as_deref(), Some("And U3"));
    assert_eq!(all.talk.items.len(), 3);
}

#[test]
fn stopped_before_it_was_read_is_over_as_well() {
    let mut all = Try::new();
    all.say("Check it");
    all.talk.run.as_mut().unwrap().stopping = Some(all.now());
    all.talk.dropped("Check it", all.now());
    assert!(!all.talk.is_busy());
    assert_eq!(all.seen(), ["> Check it", "Stopped after 0s"]);
}

#[test]
fn a_failure_and_a_notice_never_fold() {
    let mut all = Try::new();
    all.say("Why?");
    let step = all.step("U1");
    all.talk.step(step, State::Done);
    all.talk.note(What::Notice("Mind this.".to_owned()));
    all.talk.end(State::Failed, all.now());
    all.talk.note(What::Failure(Default::default(), Failure::Offline));
    assert_eq!(all.seen()[1..], ["Worked for 0s ›", "! Mind this.", "! Offline"]);
}

#[test]
fn trouble_is_named_until_it_gets_through() {
    let mut all = Try::new();
    all.say("Why?");
    all.talk.enter(Phase::Offline);
    assert_eq!(all.seen()[2], "* Offline");
    all.step("U1");
    assert_eq!(all.seen()[2..], ["Reading U1…"]);
}

#[test]
fn times_are_said_in_two_units_at_most() {
    let said = |seconds| lasted(Duration::from_secs(seconds));
    assert_eq!([said(59), said(130), said(3900)], ["59s", "2m 10s", "1h 5m"]);
}

#[test]
fn each_answer_is_signed_and_a_handover_is_marked() {
    let mut all = Try::new();
    let ask = |all: &mut Try, kind: Kind, model: &str| {
        all.talk.asked = Answerer {
            kind,
            ..Answerer::default()
        };
        all.say("Why?");
        all.talk.answered_by(model.to_owned());
        all.answer("So.");
        all.talk.end(State::Done, all.now());
    };
    ask(&mut all, Kind::Claude, "Opus 5.5");
    assert_eq!(all.seen(), ["> Why?", "Worked for 0s", "So."], "also without any steps");
    ask(&mut all, Kind::Claude, "Haiku 5.5");
    ask(&mut all, Kind::Codex, "GPT-5.5");
    let seen = all.seen();
    assert_eq!(seen[3], "> Why?", "another model of the same agent is no handover");
    assert_eq!(seen[6..8], ["- Haiku 5.5 to GPT-5.5", "> Why?"]);
    let all_rows = rows(&all.talk, &all.open, all.now());
    let signed = all_rows.iter().flatten().filter_map(|row| match row {
        Row::Work(work) => work.head.as_ref()?.by.map(Answerer::in_full),
        _ => None,
    });
    let signed: Vec<_> = signed.collect();
    assert_eq!(
        signed,
        ["Claude Code: Opus 5.5", "Claude Code: Haiku 5.5", "Codex: GPT-5.5"]
    );
}
