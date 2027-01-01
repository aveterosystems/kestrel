//! `read_layout_needs`: what the circuit needs of its layout, and whether the board gives it.

use ecad_actions::{
    needs::{Listed, all_of, heading, is_missed, source, whole, without_limit},
    words::counted,
};
use ecad_assist::{StepWords, Tool};
use ecad_needs::{Need, Origin, judge, part_id};
use serde_json::{Value, json};

use super::{Answer, Known, given, steps::named};

pub(super) fn tool() -> Tool {
    Tool {
        name: "read_layout_needs",
        about: "What the circuit needs of its layout, such as capacitors at their pins and small current loops. Each \
                with why, its source and what the board has now.",
        takes: json!({
            "parts": { "type": "array", "items": { "type": "string" } },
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
    // Many share a source, so each is written once.
    let mut sources: Vec<String> = vec![];
    let line = |(need, judged): (&Need, _)| {
        let mark = if is_missed(judged) { "NOT MET: " } else { "" };
        let number = (!matches!(need.origin, Origin::Found(None))).then(|| {
            let source = source(&need.origin);
            let at = sources.iter().position(|other| *other == source);
            at.unwrap_or_else(|| {
                sources.push(source);
                sources.len() - 1
            })
        });
        let number = number.map_or_else(String::new, |n| format!(" [{}]", n + 1));
        format!("- {mark}{}{number}", whole(&design.board, need, judged))
    };
    let wrong = wrong.iter().map(|one| heading(&design.board, &one.need));
    let wrong = wrong.map(|heading| format!("- Marked as wrong, doesn't count: {heading}"));
    let open = without_limit(&design.board, &needs, &judged).map(|open| format!(" {open}"));
    let lines: Vec<String> = needs.iter().zip(&judged).map(line).chain(wrong).collect();
    let sources = sources
        .iter()
        .enumerate()
        .map(|(n, source)| format!("\n[{}] {source}", n + 1));
    Ok(Answer {
        text: format!(
            "{}, {missed} not met.{}\n{}\nSources, where none is given it's a rule of thumb:{}",
            counted(needs.len(), "need"),
            open.unwrap_or_default(),
            lines.join("\n"),
            sources.collect::<String>()
        ),
        figure: format!("{missed} not met"),
        ..Answer::default()
    })
}
