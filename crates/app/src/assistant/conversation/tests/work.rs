//! What is seen of the work: all of it while it goes on, and one line afterwards.

use ecad_assist::Phase;

use super::Try;
use crate::assistant::conversation::State;

#[test]
fn what_it_did_is_seen_while_it_works_and_folds_once_it_answers() {
    let mut all = Try::new();
    all.say("Why?");
    all.talk.enter(Phase::Starting);
    assert_eq!(all.seen(), ["> Why?", "Working for 0s", "* Starting"]);
    all.seconds = 3;
    all.talk.enter(Phase::Thinking);
    assert_eq!(all.seen()[1..], ["Working for 3s", "* Thinking"]);
    all.talk.think("**I look** at U3 first. Then", all.now());
    assert_eq!(all.seen()[1..], ["Working for 3s", "thought I look at U3 first"]);
    let step = all.step("U3");
    assert_eq!(all.seen()[2..], ["thought I look at U3 first", "Reading U3…"]);
    all.talk.step(step, State::Done);
    let step = all.step("U9");
    all.talk.step(step, State::Failed);
    all.talk.enter(Phase::Asked);
    let work = ["thought I look at U3 first", "Read U3", "Couldn't read U9"];
    assert_eq!(all.seen()[2..5], work);
    assert_eq!(all.seen()[5], "* Thinking", "it has begun, so nobody waits for it");
    all.answer("It is hot.");
    assert_eq!(all.seen()[1..], ["Working for 3s ›", "It is hot."]);
    all.seconds = 130;
    all.talk.end(State::Done, all.now());
    assert_eq!(all.seen(), ["> Why?", "Worked for 2m 10s ›", "It is hot."]);
    all.unfold();
    assert_eq!(all.seen()[1], "Worked for 2m 10s ⌄");
    assert_eq!(all.seen()[2..5], work);
    assert_eq!(all.seen()[5], "It is hot.");
}

#[test]
fn a_long_list_folds_to_its_last_few() {
    let mut all = Try::new();
    all.say("Read all");
    let slow = all.step("U1");
    for part in 2..=7 {
        let step = all.step(&format!("U{part}"));
        all.talk.step(step, State::Done);
    }
    // A line that stands for one step would save nothing.
    assert_eq!(all.seen()[1..3], ["Working for 0s", "Reading U1…"]);
    let step = all.step("U8");
    all.talk.step(step, State::Done);
    let seen = all.seen();
    assert_eq!(seen[1..4], ["Working for 0s ›", "2 earlier steps", "Read U3"]);
    assert_eq!(
        seen[8..],
        ["Read U8", "Reading U1…", "* Thinking"],
        "what still runs is told below"
    );
    all.unfold();
    let seen = all.seen();
    assert_eq!(seen[1..4], ["Working for 0s ⌄", "Reading U1…", "Read U2"]);
    assert_eq!(seen.len(), 11);
    all.talk.step(slow, State::Done);
    assert_eq!(all.seen()[2], "Read U1");
}

/// Nothing may change its place, or it would jump.
#[test]
fn what_is_said_between_steps_keeps_its_place() {
    let mut all = Try::new();
    all.say("Build it");
    let step = all.step("U1");
    all.talk.step(step, State::Done);
    all.answer("Now the memory.");
    let step = all.step("U2");
    assert_eq!(all.seen()[1..], ["Working for 0s ›", "Now the memory.", "Reading U2…"]);
    all.talk.step(step, State::Done);
    all.answer("Done.");
    assert_eq!(all.seen()[1..], ["Working for 0s ›", "Done."]);
    all.talk.end(State::Done, all.now());
    assert_eq!(all.seen()[1..], ["Worked for 0s ›", "Done."]);
    all.unfold();
    assert_eq!(all.seen()[2..], ["Read U1", "Now the memory.", "Read U2", "Done."]);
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
    assert_eq!(all.seen()[3..], ["Reading U1…"]);
    all.talk.step(step, State::Done);
    // What only reads is given little.
    all.talk.prepare("read_parts");
    all.talk.prepared(5_000);
    assert_eq!(all.seen()[3..], ["Read U1", "* Thinking"]);
    // Nothing is left of it once the work is over, or in the next piece of work.
    all.talk.prepare("draw_circuit");
    all.talk.end(State::Stopped, all.now());
    all.say("Go on");
    assert_eq!(all.seen().last().unwrap(), "* Asked");
}

#[test]
fn a_thought_without_words_leaves_nothing_behind() {
    let mut all = Try::new();
    all.say("Why?");
    all.talk.enter(Phase::Thinking);
    all.talk.think("", all.now());
    assert_eq!(all.seen()[1..], ["Working for 0s", "* Thinking"]);
    let step = all.step("U3");
    assert_eq!(all.seen()[1..], ["Working for 0s", "Reading U3…"]);
    all.talk.step(step, State::Done);
    all.answer("So.");
    all.talk.end(State::Done, all.now());
    all.unfold();
    assert_eq!(all.seen()[1..], ["Worked for 0s ⌄", "Read U3", "So."]);
}
