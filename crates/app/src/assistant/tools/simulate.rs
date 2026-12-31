//! `simulate`: voltage drop and heat over the board, with the loads that are set or others given for the
//! question, how whole its ground is, its switching loops, its decoupling and its emissions; and the circuit of the
//! schematic in ngspice, which `circuit` answers.

use ecad_actions::loads::tried;
use ecad_assist::{StepWords, Tool};
use ecad_sim::{Aim, Control, Failure, Setup, Solver, Study};
use serde_json::{Value, json};

use super::{Answer, Known, circuit, decoupling, emissions, ground, loops, results, solved_picture};
use crate::background::on_few_cores;

pub(super) fn tool() -> Tool {
    Tool {
        name: "simulate",
        about: "drop or heat: board copper with loads set; ground: cuts in its plane, return detours; \
                loops: loop inductance; decoupling: impedance at net's loads, figures volts ripple_percent step_amps \
                up_to_mhz regulator_mohm regulator_nh. emissions: figures standard (cispr32 fcc) class metres \
                cable_m source mhz rise_ns duty_percent amps. circuit: ngspice; figures: analysis (op dc ac tran noise), its \
                settings, run {how: sweep|monte_carlo|worst_case}, tuned {R1:2200}, signals, at.",
        takes: json!({
            "what": { "enum": ["drop", "heat", "ground", "loops", "decoupling", "emissions", "circuit"] },
            "net": { "type": "string" },
            "figures": {},
            "loads": {
                "type": "array",
                "items": { "type": "object" },
                "description": "Tried once, as for set_loads, no source.",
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
                    Some("circuit") => "the circuit",
                    Some("emissions") => "emissions",
                    _ => "voltage drop",
                }
                .to_owned()
            },
        },
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    if given["what"] == "circuit" {
        return circuit::answer(known, &given["figures"]);
    }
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
    if given["what"] == "emissions" {
        return emissions::answer(known, given);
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
