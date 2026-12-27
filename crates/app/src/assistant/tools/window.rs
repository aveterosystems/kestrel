//! Tools that the window answers and not the design: questions for the user, and the plan the user follows the work by.

use std::{sync::mpsc, time::Duration};

use ecad_assist::{StepWords, Tool};
use serde_json::{Value, json};

use super::{Known, given};
use crate::assistant::conversation::{Choice, Question, Reply, Stage};

/// The most questions at a time, and choices of one. More than that nobody reads.
const QUESTIONS: usize = 4;
const CHOICES: usize = 5;
/// How often is looked whether the user has stopped the work.
const LOOK: Duration = Duration::from_millis(100);

/// What a tool wants of the window.
pub(in crate::assistant) enum Request {
    Ask(Vec<Question>),
    Plan(Vec<Stage>),
    /// A stage is done, by its name or else the current one, with what was settled in it.
    Finished(Option<String>, Vec<String>),
}

pub(super) const TOOLS: [fn() -> Tool; 3] = [
    || Tool {
        name: "ask_user",
        about: "Asks the user one to four questions and waits for the answers. Only for what changes the result and \
                can't be found out or sensibly assumed. Never put a question in an answer instead.",
        takes: json!({
            "questions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "question": { "type": "string", "description": "One short sentence, with the figures that matter." },
                        "choices": {
                            "type": "array",
                            "description": "Two to five, the one you recommend first. The user can also type an answer.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "name": { "type": "string", "description": "The choice, in one to five words." },
                                    "why": { "type": "string", "description": "What speaks for it, in a few words." },
                                },
                                "required": ["name"],
                            },
                        },
                    },
                    "required": ["question", "choices"],
                },
            },
        }),
        needs: &["questions"],
        changes: true,
        words: WORDS,
    },
    || Tool {
        name: "set_plan",
        about: "Shows the user your plan for work of several stages, such as circuit, placement, routing. Call it before \
                the first change, and again when the plan changes, with the stages still to do. Those that are done stay.",
        takes: json!({
            "stages": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string", "description": "One to three words." },
                        "settled": {
                            "type": "array", "items": { "type": "string" },
                            "description": "What is settled for it, a few words each: parts, currents, sizes, assumptions.",
                        },
                    },
                    "required": ["title"],
                },
            },
        }),
        needs: &["stages"],
        changes: true,
        words: WORDS,
    },
    || Tool {
        name: "finish_stage",
        about: "Says that a stage of the plan is done and checked. The answer says whether to go on or to stop for the \
                user to look at it.",
        takes: json!({
            "stage": { "type": "string", "description": "Its title. Leave out for the current one." },
            "settled": {
                "type": "array", "items": { "type": "string" },
                "description": "What was settled in it that the plan doesn't say yet, a few words each.",
            },
        }),
        needs: &[],
        changes: true,
        words: WORDS,
    },
];

/// These are no steps: the questions and the plan are shown as they are.
const WORDS: StepWords = StepWords {
    running: "Asking",
    done: "Asked",
    failed: "Couldn't ask",
    what: |_| "you".to_owned(),
};

/// What one of these tools wants. `None` when it is another tool.
pub(super) fn request(name: &str, given: &Value) -> Option<Result<Request, String>> {
    match name {
        "ask_user" => Some(questions(given).map(Request::Ask)),
        "set_plan" => Some(stages(given).map(Request::Plan)),
        "finish_stage" => Some(Ok(Request::Finished(
            text(&given["stage"]),
            given::names(given, "settled"),
        ))),
        _ => None,
    }
}

/// Hands it to the window, and waits for as long as the user takes.
pub(super) fn answered(
    request: Request,
    hand_over: &(dyn Fn(Request, Reply) + Send + Sync),
    known: &Known,
) -> Result<String, String> {
    let (reply, answer) = mpsc::channel();
    hand_over(request, reply);
    loop {
        match answer.recv_timeout(LOOK) {
            Ok(answer) => return answer,
            Err(mpsc::RecvTimeoutError::Timeout) if !known.is_stopped() => {}
            Err(_) => return Err("Stopped. There is no answer.".to_owned()),
        }
    }
}

fn questions(given: &Value) -> Result<Vec<Question>, String> {
    let all = given["questions"].as_array().map_or(&[][..], Vec::as_slice);
    if !(1..=QUESTIONS).contains(&all.len()) {
        return Err(format!("Give one to {QUESTIONS} questions, and not {}.", all.len()));
    }
    all.iter().map(question).collect()
}

fn question(given: &Value) -> Result<Question, String> {
    let asks = text(&given["question"]).ok_or("A question has no words.")?;
    let choice = |given: &Value| {
        let name = text(&given["name"]).or_else(|| text(given))?;
        let why = text(&given["why"]).unwrap_or_default();
        Some(Choice { name, why })
    };
    let choices: Vec<Choice> = given["choices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(choice)
        .collect();
    match (1..=CHOICES).contains(&choices.len()) {
        true => Ok(Question { asks, choices }),
        false => Err(format!("Give two to {CHOICES} choices for “{asks}”.")),
    }
}

fn stages(given: &Value) -> Result<Vec<Stage>, String> {
    let all = given["stages"].as_array().into_iter().flatten();
    let stage = |given: &Value| text(&given["title"]).map(|title| Stage::new(title, given::names(given, "settled")));
    let stages: Vec<Stage> = all.filter_map(stage).collect();
    match stages.is_empty() {
        true => Err("Give the stages of the plan, each with a title.".to_owned()),
        false => Ok(stages),
    }
}

fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}
