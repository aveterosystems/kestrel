//! Tests of the rows: what is seen while it works, what folds, and what never does.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use serde_json::json;

use super::{
    Item, State, Talk, What,
    rows::{Live, Row, lasted, rows},
};
use crate::assistant::tools::{Step, tool};
use ecad_assist::{Failure, Phase};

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
        Row::Message(item, message) => {
            let note = match item.state {
                State::Waiting => " (waiting)",
                State::Stopped if message.began.is_none() => " (not read)",
                _ if message.is_steer => " (read at work)",
                _ => "",
            };
            format!("> {}{note}", message.words)
        }
        Row::Working(time) => format!("Working for {}", lasted(*time)),
        Row::Live(live) => match live {
            Live::Stopping => "* stopping".to_owned(),
            Live::Step(step, state) => format!("* {}", step.told(*state)),
            Live::Thought(words) => format!("* {words}"),
            Live::Writing => "* writing".to_owned(),
            Live::Phase(phase) => format!("* {phase:?}"),
        },
        Row::Fold {
            words, is_open, work, ..
        } => {
            let line = format!("{words}{}", if is_open.is_some() { " ›" } else { "" });
            return [line].into_iter().chain(work.iter().map(|item| told(item))).collect();
        }
        Row::Item(item) => told(item),
    };
    vec![one]
}

fn told(item: &Item) -> String {
    match &item.what {
        What::Message(message) => message.words.clone(),
        What::Answer(text) => text.words.text.clone(),
        What::Thought(text) => format!("thought {}", text.words.text),
        What::Step(step) => step.told(item.state),
        What::Notice(words) => format!("! {words}"),
        What::Failure(why) => format!("! {why:?}"),
        What::PastStep { words, .. } => words.clone(),
        What::PastFailure(words) => format!("! {words}"),
    }
}

#[test]
fn one_row_is_replaced_while_it_works_and_all_folds_afterwards() {
    let mut all = Try::new();
    all.say("Why?");
    all.talk.enter(Phase::Starting);
    assert_eq!(all.seen(), ["> Why?", "Working for 0s", "* Starting"]);
    all.seconds = 3;
    all.talk.enter(Phase::Thinking);
    assert_eq!(all.seen()[1..], ["Working for 3s", "* Thinking"]);
    all.talk.think("**I look** at U3 first. Then", all.now());
    assert_eq!(all.seen()[1..], ["Working for 3s", "* I look at U3 first"]);
    let step = all.step("U3");
    assert_eq!(all.seen()[1..], ["Working for 3s", "* Reading U3"]);
    all.talk.step(step, State::Done);
    let step = all.step("U9");
    all.talk.step(step, State::Failed);
    all.talk.enter(Phase::Asked);
    assert_eq!(all.seen()[1..], ["Working for 3s", "* Couldn't read U9"]);
    all.answer("It is hot.");
    assert_eq!(all.seen()[1..], ["Working for 3s", "It is hot."]);
    all.seconds = 130;
    all.talk.end(State::Done, all.now());
    assert_eq!(all.seen(), ["> Why?", "Worked for 2m 10s ›", "It is hot."]);
    all.open.insert(all.talk.items[0].id);
    let open = [
        "thought **I look** at U3 first. Then",
        "Read U3",
        "Couldn't read U9",
        "It is hot.",
    ];
    assert_eq!(all.seen()[2..], open);
}

#[test]
fn several_steps_at_once_show_one_that_still_runs() {
    let mut all = Try::new();
    all.say("Why?");
    let first = all.step("U1");
    let second = all.step("U2");
    all.talk.step(second, State::Done);
    assert_eq!(all.seen()[2], "* Reading U1");
    all.talk.step(first, State::Done);
    assert_eq!(all.seen()[2], "* Read U2");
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
        "* Reading U1",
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
    assert_eq!(all.seen()[2..], ["> Only the top (read at work)", "Fine."]);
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
    assert_eq!(all.seen(), ["> One", "1", "> Two", "Working for 0s", "* Asked"]);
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
    assert_eq!(all.seen()[2], "* stopping");
    all.seconds = 12;
    all.talk.dropped("And U3", all.now());
    all.talk.end(State::Stopped, all.now());
    // The end of what a tool was still at.
    all.talk.step(late, State::Done);
    all.open.insert(all.talk.items[0].id);
    let seen = [
        "> Check it",
        "Stopped after 12s ›",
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
    all.talk.note(What::Failure(Failure::Offline));
    assert_eq!(all.seen()[1..], ["Worked for 0s ›", "! Mind this.", "! Offline"]);
}

#[test]
fn trouble_is_named_until_it_gets_through() {
    let mut all = Try::new();
    all.say("Why?");
    all.talk.enter(Phase::Offline);
    assert_eq!(all.seen()[2], "* Offline");
    all.step("U1");
    assert_eq!(all.seen()[2], "* Reading U1");
}

#[test]
fn times_are_said_in_two_units_at_most() {
    let said = |seconds| lasted(Duration::from_secs(seconds));
    assert_eq!([said(59), said(130), said(3900)], ["59s", "2m 10s", "1h 5m"]);
}
