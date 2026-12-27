//! `read_setup`: how the board is built, and the rules its copper keeps to.

use ecad_assist::{StepWords, Tool};
use ecad_edit::MakerLimits;
use ecad_model::{Limit, NetClass, StackKind, StackLayer};
use ecad_rules::{limits_in_force, usual_class};
use serde_json::{Value, json};

use super::{
    Answer, Known,
    writing::{listed, mm},
};

pub(super) fn tool() -> Tool {
    Tool {
        name: "read_setup",
        about: "The layer stack, the limits of the board, the net classes with their rules, and the project's own rules.",
        takes: json!({}),
        needs: &[],
        changes: false,
        words: StepWords {
            running: "Reading",
            done: "Read",
            failed: "Couldn't read",
            what: |_| "the board setup".to_owned(),
        },
    }
}

pub(super) fn answer(known: &Known, _: &Value) -> Result<Answer, String> {
    let (design, board) = (&known.design, &known.design.board);
    let mut out = vec![
        format!("Board thickness: {}", mm(board.thickness)),
        "Layer stack from the top:".to_owned(),
    ];
    out.extend(board.stackup.iter().map(layer));
    if board.stackup.is_empty() {
        out.push("- none, so thicknesses and materials are unknown. set_layers gives it one".to_owned());
    }
    out.push(format!("Smallest allowed on this board: {}", limits(known)));
    out.push("Net classes:".to_owned());
    out.extend(board.classes.iter().enumerate().map(|(at, one)| class(known, at, one)));
    match &design.demands.board {
        Ok(settings) => out.extend(
            settings
                .custom_rules
                .as_ref()
                .map(|rules| format!("The project's own rules:\n{rules}")),
        ),
        Err(why) => out.push(format!("Couldn't read the rest of the rules. {why}")),
    }
    Ok(Answer::new(out.join("\n")))
}

fn layer(layer: &StackLayer) -> String {
    let kind = match layer.kind {
        StackKind::Copper(_) => "copper",
        StackKind::Core => "core",
        StackKind::Prepreg => "prepreg",
        StackKind::Finish => "finish",
    };
    let material = layer.material.iter().map(|name| name.to_string());
    let dielectric = layer.permittivity.map(|e| format!("permittivity {e}"));
    let loss = layer.loss_tangent.map(|loss| format!("loss tangent {loss}"));
    let more: String = material
        .chain(dielectric)
        .chain(loss)
        .map(|word| format!(", {word}"))
        .collect();
    format!("- {}: {kind}, {}{more}", layer.name, mm(layer.thickness))
}

/// What counts for each, and whose figures they are.
fn limits(known: &Known) -> String {
    let board = &known.design.board;
    let limits = limits_in_force(&board.limits);
    let all = Limit::ALL.into_iter().filter_map(|limit| {
        let length = limit.of(&limits)?;
        Some(format!("{} {}", limit.title().to_lowercase(), mm(length)))
    });
    let whose = match MakerLimits::on(board) {
        None => "No board maker's limits. set_layers takes one's".to_owned(),
        Some((maker, others)) => {
            let others: Vec<String> = others.iter().map(|limit| limit.title().to_lowercase()).collect();
            let but = if others.is_empty() {
                String::new()
            } else {
                format!(" but for {}", others.join(", "))
            };
            format!(
                "Those of {}, usual service, {}{but}. {}",
                maker.name,
                maker.about(),
                maker.note
            )
        }
    };
    format!("{}. {}", listed(all, 8), whose.trim())
}

fn class(known: &Known, at: usize, class: &NetClass) -> String {
    // What the default class leaves open counts as well. The others leave that to it.
    let usual = if at == 0 { usual_class() } else { NetClass::default() };
    let figures = [
        ("clearance", class.clearance.or(usual.clearance)),
        ("track width", class.track_width.or(usual.track_width)),
        ("via size", class.via_size.or(usual.via_size)),
        ("via hole", class.via_drill.or(usual.via_drill)),
        ("pair width", class.pair_width.or(usual.pair_width)),
        ("pair gap", class.pair_gap.or(usual.pair_gap)),
    ];
    let figures = figures
        .into_iter()
        .filter_map(|(what, length)| Some(format!("{what} {}", mm(length?))));
    let nets = &known.design.board.nets;
    let on = known
        .design
        .facts
        .net_list
        .iter()
        .filter(|net| nets[net.0 as usize].class as usize == at);
    let on: Vec<String> = on.map(|net| known.net_name(*net)).collect();
    format!(
        "- {}: {}. {} nets: {}",
        class.name,
        listed(figures, 6),
        on.len(),
        listed(&on, 20)
    )
}
