//! `simulate`: voltage drop and heat over the board, with what the user has set up or with currents given for the
//! question.

use ecad_assist::{StepWords, Tool};
use ecad_sim::{Aim, Control, Failure, Setup, Solver, Study};
use serde_json::{Value, json};

use super::{Answer, Known, loads, results};
use crate::background::on_few_cores;

pub(super) fn tool() -> Tool {
    Tool {
        name: "simulate",
        about: "Solves the board's copper for voltage drop and current, or for temperature. It uses the supplies and loads \
                the user has set up. More can be given for this question only, and nothing of that is kept. Take them from \
                what the user says, or name where they are from. It takes seconds to a minute.",
        takes: json!({
            "what": { "type": "string", "enum": ["drop", "heat"] },
            "loads": {
                "type": "array",
                "description": "What parts take from a supply net.",
                "items": {
                    "type": "object",
                    "properties": {
                        "part": { "type": "string" }, "net": { "type": "string" },
                        "amps": { "type": "number" }, "watts": { "type": "number" },
                    },
                    "required": ["part", "net"],
                },
            },
            "supplies": {
                "type": "array",
                "description": "What feeds a net. Only needed where overview doesn't know it, or to try another.",
                "items": {
                    "type": "object",
                    "properties": {
                        "net": { "type": "string" }, "part": { "type": "string" }, "volts": { "type": "number" },
                    },
                    "required": ["net", "part", "volts"],
                },
            },
            "heat": {
                "type": "array",
                "description": "Watts that parts give off, for heat.",
                "items": {
                    "type": "object",
                    "properties": { "part": { "type": "string" }, "watts": { "type": "number" } },
                    "required": ["part", "watts"],
                },
            },
        }),
        needs: &["what"],
        changes: false,
        words: StepWords {
            running: "Solving",
            done: "Solved",
            failed: "Couldn't solve",
            what: |given| {
                if given["what"] == "heat" {
                    "heat"
                } else {
                    "voltage drop"
                }
                .to_owned()
            },
        },
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    if !known.design.has_board {
        return Err("There is no board to simulate yet.".to_owned());
    }
    let is_heat = given["what"] == "heat";
    let setup = loads::with(known, given)?;
    let study = study(&setup, is_heat)?;
    let control = Control {
        stop: Some(&known.stop),
        progress: None,
    };
    let solve = || Solver::new(&known.design.board).solve(&setup, study, &Aim::default(), &control, |_| {});
    let found = on_few_cores(solve).map_err(why)?;
    let is_tried = setup != known.setup;
    let mut answer = match is_heat {
        true => results::heat(known, &found, &setup),
        false => results::drop(known, &found, &setup),
    };
    answer.text += &results::notes(&found, is_tried);
    Ok(answer)
}

/// What can be worked out with this.
fn study(setup: &Setup, is_heat: bool) -> Result<Study, String> {
    let is_powered = !setup.sources.is_empty() && !setup.loads.is_empty();
    match (is_heat, is_powered, setup.parts.is_empty()) {
        (false, true, _) => Ok(Study::Power),
        (false, false, _) => Err(
            "Nothing takes current yet. Give loads, with the amps of each part. If nobody has said \
                                  them, ask the user."
                .to_owned(),
        ),
        (true, true, _) => Ok(Study::Both),
        (true, false, false) => Ok(Study::Heat),
        (true, false, true) => Err(
            "No part gives off heat yet. Give heat, with the watts of each part, or loads. If \
                                    nobody has said them, ask the user."
                .to_owned(),
        ),
    }
}

fn why(failure: Failure) -> String {
    match failure {
        Failure::Stopped => "The simulation was stopped.".to_owned(),
        Failure::NotSolved => "The solver didn't converge, so there is no figure.".to_owned(),
        Failure::Problems(all) => {
            let all: Vec<String> = all.into_iter().map(|problem| problem.text).collect();
            format!("It can't be solved yet. {}", all.join(" "))
        }
    }
}
