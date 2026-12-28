//! Tests of the rows: what is seen while it works, what folds, and what never does.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use serde_json::json;

use super::{
    Answerer, Item, Plan, Question, Questions, Stage, State, Talk, What,
    rows::{Live, Row, lasted, rows},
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
        Row::Handover { from, to, .. } => format!("- {} to {}", from.name(), to.name()),
        Row::Working { time, .. } => format!("Working for {}", lasted(*time)),
        Row::Live(live) => match live {
            Live::Stopping => "* stopping".to_owned(),
            Live::Step(step, state) => format!("* {}", step.told(*state)),
            Live::Thought(words) | Live::Preparing(words) => format!("* {words}"),
            Live::Asking => "* asking".to_owned(),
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
        What::Questions(questions) => format!("? {}", questions.in_words()),
        What::Plan(plan) => plan.in_words(),
        What::Notice(words) => format!("! {words}"),
        What::Failure(_, why) => format!("! {why:?}"),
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

/// Writing down a large circuit takes over a minute, in which the answer before it looked as if it still went on.
#[test]
fn what_is_written_for_a_tool_is_told_until_the_tool_begins() {
    let mut all = Try::new();
    all.say("Draw it");
    all.talk.enter(Phase::Asked);
    all.answer("Now the memory.");
    assert_eq!(all.seen()[1..], ["Working for 0s", "Now the memory."]);
    all.talk.prepare("draw_circuit");
    assert_eq!(all.seen()[2..], ["Now the memory.", "* Preparing the circuit"]);
    (0..3).for_each(|_| all.talk.prepared(4_100));
    assert_eq!(all.seen()[3], "* Preparing the circuit, 12k characters so far");
    let step = all.step("U1");
    assert_eq!(all.seen()[3], "* Reading U1");
    all.talk.step(step, State::Done);
    // What only reads is given little.
    all.talk.prepare("read_parts");
    all.talk.prepared(5_000);
    assert_eq!(all.seen()[3], "* Read U1");
    // Nothing is left of it once the work is over, or in the next piece of work.
    all.talk.prepare("draw_circuit");
    all.talk.end(State::Stopped, all.now());
    all.say("Go on");
    assert_eq!(all.seen().last().unwrap(), "* Asked");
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
    assert_eq!(all.seen()[2], "* Reading U1");
}

#[test]
fn times_are_said_in_two_units_at_most() {
    let said = |seconds| lasted(Duration::from_secs(seconds));
    assert_eq!([said(59), said(130), said(3900)], ["59s", "2m 10s", "1h 5m"]);
}

/// Work on a plan of two stages, of which the first is done.
fn planned() -> Try {
    let mut all = Try::new();
    all.say("Build it");
    let stages = ["Circuit", "Routing"].map(|title| Stage::new(title.to_owned(), vec![]));
    let step = all.step("U1");
    all.talk.step(step, State::Done);
    all.talk.begin_plan(Plan::of(stages.to_vec()), all.now());
    all.seconds = 4;
    let now = all.now();
    all.talk.plan_mut().unwrap().finish(None, vec![], false, now).unwrap();
    all
}

#[test]
fn the_plan_stands_above_the_work_and_goes_along() {
    let mut all = planned();
    let plan = "Plan: Circuit (done, not accepted yet), Routing.";
    assert_eq!(all.seen()[..3], ["> Build it", plan, "Working for 4s"]);
    all.answer("Look at U1.");
    all.talk.end(State::Done, all.now());
    assert_eq!(
        all.seen(),
        ["> Build it", plan, "Worked for 4s ›", "Look at U1."],
        "the plan never folds"
    );
    all.talk.plan_mut().unwrap().decide(true);
    all.say("Go on");
    let plan = "Plan: Circuit (accepted), Routing.";
    assert_eq!(all.seen()[3..5], ["> Go on", plan]);
    all.seconds = 9;
    let now = all.now();
    assert_eq!(all.talk.plan().unwrap().time_of(1, now).as_secs(), 5);
    // One that is over stays where it was.
    all.talk.plan_mut().unwrap().finish(None, vec![], false, now).unwrap();
    all.talk.plan_mut().unwrap().decide(true);
    all.talk.end(State::Done, now);
    all.say("Thanks");
    assert_eq!(all.seen().last().unwrap(), "* Asked");
    assert_eq!(all.seen()[4], "Plan: Circuit (accepted), Routing (accepted).");
}

#[test]
fn while_it_asks_the_clock_stands_still() {
    let mut all = planned();
    let (reply, _answer) = std::sync::mpsc::channel();
    let question = Question {
        asks: "Which size?".to_owned(),
        choices: vec![],
    };
    all.talk.ask(Questions::new(vec![question], reply), all.now());
    all.seconds = 60;
    let seen = all.seen();
    assert_eq!(seen[2], "Working for 4s");
    assert_eq!(seen.last().unwrap(), "* asking");
    let now = all.now();
    all.talk.answer_question("50 mm".to_owned(), now);
    all.seconds = 61;
    let seen = all.seen();
    assert_eq!(seen[2..4], ["Working for 5s", "? Which size? 50 mm"]);
    assert_eq!(all.talk.plan().unwrap().time_of(1, all.now()).as_secs(), 1);
}

#[test]
fn a_datasheet_that_is_waited_for_stops_the_clock_too() {
    let mut all = planned();
    let (reply, _answer) = std::sync::mpsc::channel();
    let question = Question {
        asks: "Which size?".to_owned(),
        choices: vec![],
    };
    let now = all.now();
    all.talk.want_document(true, now);
    all.seconds = 20;
    assert_eq!(all.seen().last().unwrap(), "* asking");
    all.talk.ask(Questions::new(vec![question], reply), all.now());
    all.seconds = 40;
    let now = all.now();
    all.talk.want_document(false, now);
    all.seconds = 60;
    assert_eq!(all.seen()[2], "Working for 4s", "the question is still open");
    let now = all.now();
    all.talk.answer_question("50 mm".to_owned(), now);
    all.seconds = 61;
    assert_eq!(all.seen()[2], "Working for 5s");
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
        Row::Fold { by, .. } => by.map(Answerer::in_full),
        _ => None,
    });
    let signed: Vec<_> = signed.collect();
    assert_eq!(
        signed,
        ["Claude Code: Opus 5.5", "Claude Code: Haiku 5.5", "Codex: GPT-5.5"]
    );
}
