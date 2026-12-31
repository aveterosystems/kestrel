//! `simulate`: voltage drop and heat over the board, with the loads that are set or others given for the
//! question, how whole its ground is, its switching loops and its decoupling.

use ecad_actions::loads::tried;
use ecad_assist::{StepWords, Tool};
use ecad_sim::{Aim, Control, Failure, Setup, Solver, Study};
use serde_json::{Value, json};

use super::{Answer, Known, decoupling, ground, loops, results, solved_picture};
use crate::background::on_few_cores;

pub(super) fn tool() -> Tool {
    Tool {
        name: "simulate",
        about: "Solves the board's copper for voltage drop and current, or for temperature, with the loads that are \
                set. ground needs none: tracks on the ground layer, the cuts they make in it and how much further \
                return currents go for them. loops needs none: the inductance of each switching loop. decoupling needs net: the impedance each \
                load sees into that supply from 10 kHz to 1 GHz against V · ripple / step; the other figures are \
                optional and as in the Decoupling section of the window.",
        takes: json!({
            "what": { "enum": ["drop", "heat", "ground", "loops", "decoupling"] },
            "net": { "type": "string", "description": "For decoupling: the supply, such as +3V3." },
            "volts": { "type": "number", "description": "For decoupling: the supply's voltage." },
            "ripple_percent": { "type": "number", "description": "For decoupling: how much it may ripple, 5 if not given." },
            "step_amps": { "type": "number", "description": "For decoupling: the step in its current." },
            "up_to_mhz": { "type": "number", "description": "For decoupling: up to where the target holds, 100 if not given." },
            "regulator_milliohms": { "type": "number", "description": "For decoupling: 1 if not given." },
            "regulator_nanohenries": { "type": "number", "description": "For decoupling: 20 if not given." },
            "loads": {
                "type": "array",
                "items": { "type": "object" },
                "description": "Others to try this once, as for set_loads, without a source.",
            },
        }),
        needs: &["what"],
        changes: false,
        words: StepWords {
            running: "Solving",
            done: "Solved",
            failed: "Couldn't solve",
            what: |given| {
                match given["what"].as_str() {
                    Some("heat") => "heat",
                    Some("ground") => "the ground",
                    Some("loops") => "switching loops",
                    Some("decoupling") => "decoupling",
                    _ => "voltage drop",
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
    if given["what"] == "ground" {
        return Ok(ground::answer(known));
    }
    if given["what"] == "loops" {
        return loops::answer(known);
    }
    if given["what"] == "decoupling" {
        return decoupling::answer(known, given);
    }
    let is_heat = given["what"] == "heat";
    let mut setup = known.setup.clone();
    tried(
        &given["loads"],
        &known.design.board,
        &known.design.schematic,
        &mut setup,
    )?;
    setup.forget_bases();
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
    answer.text += &results::notes(known, &found, &setup, is_tried);
    solved_picture::add(known, &found, is_heat, &mut answer)?;
    Ok(answer)
}

/// What can be worked out with this.
fn study(setup: &Setup, is_heat: bool) -> Result<Study, String> {
    let is_powered = !setup.sources.is_empty() && !setup.loads.is_empty();
    match (is_heat, is_powered, setup.parts.is_empty()) {
        (false, true, true) => Ok(Study::Power),
        (false, false, _) => Err("Nothing takes current yet. Use set_loads first.".to_owned()),
        // Warm copper loses more, and the card of the proposal counts that too.
        (_, true, _) => Ok(Study::Both),
        (true, false, false) => Ok(Study::Heat),
        (true, false, true) => Err("No part gives off heat yet. Use set_loads first.".to_owned()),
    }
}

pub(super) fn why(failure: Failure) -> String {
    match failure {
        Failure::Stopped => "The simulation was stopped.".to_owned(),
        Failure::NotSolved => "The solver didn't converge, so there is no figure.".to_owned(),
        Failure::Problems(all) => {
            let all: Vec<String> = all.into_iter().map(|problem| problem.text).collect();
            format!("It can't be solved yet. {}", all.join(" "))
        }
    }
}
