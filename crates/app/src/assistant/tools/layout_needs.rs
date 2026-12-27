//! `read_layout_needs`: what the circuit needs of its layout, and whether the board gives it.

use ecad_actions::{
    needs::{Listed, all_of, heading, is_missed, whole, without_limit},
    words::counted,
};
use ecad_assist::{StepWords, Tool};
use ecad_needs::{Need, judge, part_id};
use serde_json::{Value, json};

use super::{Answer, Known, given, steps::named};

pub(super) fn tool() -> Tool {
    Tool {
        name: "read_layout_needs",
        about: "What the circuit needs of its layout: capacitors at their pins, small current loops, crystals, \
            feedback, protection, connectors at the edge. Each with why, its source and what the board has now.",
        takes: json!({
            "parts": {
                "type": "array", "items": { "type": "string" },
                "description": "Only what is about these.",
            },
        }),
        needs: &[],
        changes: false,
        words: StepWords {
            running: "Looking up",
            done: "Looked up",
            failed: "Couldn't look up",
            what: |given| match given["parts"].is_null() {
                true => "what the layout needs".to_owned(),
                false => format!("what {} needs", named(given, "parts", "the layout")),
            },
        },
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let design = &known.design;
    if !design.has_board {
        return Err("There is no board yet. Bring the parts over with update_board first.".to_owned());
    }
    let parts = given::names(given, "parts");
    let ids = parts
        .iter()
        .map(|name| Ok(part_id(&design.board.footprints[known.part(name)?])));
    let ids: Vec<_> = ids.collect::<Result<_, String>>()?;
    let mut all = all_of(&design.board, &design.schematic);
    all.retain(|one| ids.is_empty() || one.need.ask.parts().iter().any(|part| ids.contains(part)));
    let (wrong, needs): (Vec<Listed>, Vec<Listed>) = all.into_iter().partition(|one| one.is_wrong);
    let needs: Vec<Need> = needs.into_iter().map(|one| one.need).collect();
    if needs.is_empty() && wrong.is_empty() {
        return Ok(Answer::new("Found nothing the layout has to take care of.".to_owned()));
    }
    let judged = judge(&design.board, &needs);
    let missed = judged.iter().filter(|judged| is_missed(judged)).count();
    let line = |(need, judged)| {
        let mark = if is_missed(judged) { "NOT MET: " } else { "" };
        format!("- {mark}{}", whole(&design.board, need, judged))
    };
    let wrong = wrong.iter().map(|one| heading(&design.board, &one.need.ask));
    let wrong = wrong.map(|heading| format!("- Marked as wrong, doesn't count: {heading}"));
    let open = without_limit(&design.board, &needs, &judged).map(|open| format!(" {open}"));
    let lines: Vec<String> = needs.iter().zip(&judged).map(line).chain(wrong).collect();
    Ok(Answer {
        text: format!(
            "{}, {missed} not met.{}\n{}",
            counted(needs.len(), "need"),
            open.unwrap_or_default(),
            lines.join("\n")
        ),
        figure: format!("{missed} not met"),
        ..Answer::default()
    })
}
