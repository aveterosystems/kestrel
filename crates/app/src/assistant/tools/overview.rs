//! `overview`: what the design is, in one page.

use ecad_assist::{StepWords, Tool};
use ecad_model::{StackKind, StackLayer};
use ecad_needs::Rail;
use ecad_sim::Demand;
use serde_json::{Value, json};

use super::{
    Answer, Known,
    writing::{counted, listed, mm, trimmed},
};
use crate::{checks::Set, design::names::net_short};

pub(super) fn tool() -> Tool {
    Tool {
        name: "overview",
        about: "What the open design is: its board and layers, sheets, supplies, what is set up for simulating, what is \
                left to route, and how many errors are known. Use it first when the question is about the design as a \
                whole.",
        takes: json!({}),
        needs: &[],
        changes: false,
        words: StepWords {
            running: "Reading",
            done: "Read",
            failed: "Couldn't read",
            what: |_| "the design".to_owned(),
        },
    }
}

pub(super) fn answer(known: &Known, _: &Value) -> Result<Answer, String> {
    let design = &known.design;
    let mut out = vec![format!("Project: {}", design.name)];
    out.push(match design.has_board {
        true => format!("{}\n{}", board(known), stackup(&design.board.stackup)),
        false => "Board: none yet, only a schematic".to_owned(),
    });
    let parts = design.facts.part_list.len();
    let nets = design.facts.net_list.len();
    out.push(format!("{}, {}", counted(parts, "part"), counted(nets, "net")));
    if let Some(variant) = design.variant() {
        out.push(format!("Variant on show: {variant}"));
    }
    let sheets = design.facts.sheet_list.iter();
    let sheets = sheets.map(|sheet| format!("{} ({})", design.sheet_name(sheet.at), counted(sheet.parts, "part")));
    out.push(format!("Sheets: {}", listed(sheets, 40)));
    if let Some(connections) = known.connections.as_ref().filter(|_| design.has_board) {
        out.push(format!("Left to route: {}", counted(connections.missing, "connection")));
    }
    out.extend(Set::ALL.into_iter().map(|set| checks(known, set)));
    out.push("Supplies, judged from the names of nets and the types of pins:".to_owned());
    out.extend(known.rails.iter().take(30).map(|rail| supply(known, rail)));
    out.push(simulated(known));
    Ok(Answer::new(out.join("\n")))
}

fn board(known: &Known) -> String {
    let (design, facts) = (&known.design, &known.design.facts);
    let size = facts.size.map_or("no outline".to_owned(), |(wide, high)| {
        format!("{} by {}", mm(wide), mm(high))
    });
    let copper = facts.copper.iter().zip(&facts.role);
    let copper = copper.map(|(layer, role)| format!("{} ({})", design.layer_name(*layer), role.to_lowercase()));
    format!(
        "Board: {size}, {} thick. Copper layers from the top: {}. {}, {}, {}",
        mm(design.board.thickness),
        listed(copper, 64),
        counted(design.board.tracks.len(), "track"),
        counted(design.board.vias.len(), "via"),
        counted(design.board.zones.len(), "area"),
    )
}

/// How thick the copper and the insulation between are, from the top.
fn stackup(stack: &[StackLayer]) -> String {
    let sheets = stack.iter().filter_map(|sheet| match sheet.kind {
        StackKind::Copper(_) => {
            let um = trimmed(sheet.thickness as f64 / 1000., 1);
            Some(format!("{} {um} µm", sheet.name))
        }
        StackKind::Core | StackKind::Prepreg => Some(mm(sheet.thickness)),
        StackKind::Finish => None,
    });
    match stack.is_empty() {
        true => {
            "Stackup: none, so copper thickness is unknown and simulations can't run. set_layers gives it one".into()
        }
        false => format!("Stackup: {}", listed(sheets, 64)),
    }
}

fn checks(known: &Known, set: Set) -> String {
    let words = match known.already_checked(set) {
        Some(found) => format!(
            "{}, {}, {} accepted by the user",
            counted(found.errors, "error"),
            counted(found.warnings, "warning"),
            found.accepted
        ),
        None => "not run on the design as it is, use run_checks".to_owned(),
    };
    format!("Checks of the {}: {words}", set.subject())
}

fn supply(known: &Known, rail: &Rail) -> String {
    let volts = rail
        .volts
        .map_or("voltage not in its name".to_owned(), |v| format!("{v} V"));
    let source = rail.source.map_or("unknown", |part| known.part_name(part));
    let loads = rail.loads.iter().map(|part| known.part_name(*part));
    format!(
        "- {}: {volts}, probably fed by {source}, goes to {}",
        known.net_name(rail.net),
        listed(loads, 12)
    )
}

/// What the user has said about supplies and loads.
fn simulated(known: &Known) -> String {
    let setup = &known.setup;
    if setup.sources.is_empty() && setup.loads.is_empty() && setup.parts.is_empty() {
        return "Simulation: nothing is set up, no part has a current or a power yet".to_owned();
    }
    let sources = setup.sources.iter();
    let sources = sources.map(|s| format!("{} {} V from {}", net_short(&s.from.net), s.volts, s.from.part));
    let loads = setup.loads.iter().map(|load| {
        let takes = match load.draws {
            Demand::Amps(amps) => format!("{amps} A"),
            Demand::Watts(watts) => format!("{watts} W"),
        };
        format!("{} takes {takes} from {}", load.from.part, net_short(&load.from.net))
    });
    let warm = setup
        .parts
        .iter()
        .map(|p| format!("{} gives off {} W", p.part, p.watts));
    format!(
        "Simulation, as the user has set it up. Supplies: {}. Loads: {}. Heat: {}. Air: {} °C",
        listed(sources, 30),
        listed(loads, 60),
        listed(warm, 60),
        setup.air.ambient_c
    )
}
