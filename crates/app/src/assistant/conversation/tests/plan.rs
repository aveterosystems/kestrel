//! The plan, and what the assistant asks the user in the middle of it.

use super::Try;
use crate::assistant::conversation::{Plan, Question, Questions, Stage, State};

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
    assert_eq!(
        seen[2..],
        ["Working for 4s", "Read U1", "* asking"],
        "the question itself is over the box"
    );
    let now = all.now();
    all.talk.answer_question("50 mm".to_owned(), now);
    all.seconds = 61;
    let seen = all.seen();
    assert_eq!(seen[2..5], ["Working for 5s", "Read U1", "? Which size? 50 mm"]);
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
