//! What has to be right with a made part before it is taken: a pad for every pin and a pin for every pad, a courtyard,
//! and pads as far apart, holes as large and rings as wide as the board asks for.

use std::sync::Arc;

use ecad_check::drc::{Checked, Finding, Kind, Limit, Progress};
use ecad_model::{Board, DesignSettings, Footprint, NetClass, Nm, SymbolDef};
use ecad_parts::{Bench, Weight, check_pins, plain_layers, without_pin};
use ecad_rules::{ItemId, Rules};

use crate::{
    strokes_of,
    words::{listed, mm},
};

/// What of the design rules a footprint can break by itself.
const OWN: [Kind; 5] = [
    Kind::Clearance,
    Kind::HoleClearance,
    Kind::HoleToHole,
    Kind::HoleSize,
    Kind::AnnularWidth,
];

/// Refuses a symbol with a pin that has no pad, or without a pin for one of the pads.
pub(super) fn pins(symbol: &SymbolDef, footprint: &Footprint) -> Result<(), String> {
    let checks = check_pins(symbol, footprint);
    let bad = checks.into_iter().filter(|check| check.weight == Weight::Bad);
    let mut wrong: Vec<String> = bad.map(|check| check.text).collect();
    let alone = without_pin(symbol, footprint);
    if !alone.is_empty() {
        wrong.push(format!(
            "The symbol has no pin for pad {}, which has to be there too.",
            listed(alone, 10)
        ));
    }
    match wrong.is_empty() {
        true => Ok(()),
        false => Err(wrong.join(" ")),
    }
}

/// Refuses a footprint that no board like this can have. What it says is for a board that asks for more than its
/// least, by its net classes.
pub(super) fn footprint(made: &Footprint, board: &Board) -> Result<Vec<String>, String> {
    let wrong = ecad_check::footprint::check(made, &plain_layers());
    if !wrong.is_empty() {
        return Err(listed(wrong.into_iter().map(|finding| finding.text), 5));
    }
    let least = NetClass {
        clearance: Some(board.limits.clearance.unwrap_or(0)),
        ..NetClass::default()
    };
    let broken = against(made, board, least);
    if !broken.is_empty() {
        return Err(format!(
            "The board doesn't allow this footprint. {}. Look at the figures again.",
            listed(broken, 5)
        ));
    }
    let usual = board.classes.first().cloned().unwrap_or_default();
    let tight = against(made, board, usual);
    Ok(match tight.is_empty() {
        true => vec![],
        false => vec![format!(
            "Closer than the Default class has it, so its nets need a class with less clearance: {}",
            listed(tight, 5)
        )],
    })
}

/// What the design rules find on a board with nothing but this footprint.
fn against(footprint: &Footprint, board: &Board, class: NetClass) -> Vec<String> {
    let bench = Bench::new(None, Some(footprint)).board;
    let bench = Board {
        limits: board.limits.clone(),
        classes: Arc::new(vec![class]),
        ..bench
    };
    let rules = Rules::new(&bench, &DesignSettings::default(), strokes_of);
    let checked = Checked::new(rules, &Progress::default());
    let findings = checked.map(|checked| checked.findings()).unwrap_or_default();
    let own = findings.iter().filter(|finding| OWN.contains(&finding.kind));
    own.map(|finding| words(finding, footprint)).collect()
}

/// Such as "Copper clearance, pads 3 and 4: 0.1 mm, needs 0.15 mm".
fn words(finding: &Finding, footprint: &Footprint) -> String {
    let number = |item: &ItemId| match item {
        ItemId::Pad(_, pad) => footprint.pads.get(*pad as usize).map(|pad| &*pad.number),
        _ => None,
    };
    let pads: Vec<&str> = finding.items.iter().filter_map(number).collect();
    let pads = match &pads[..] {
        [] => String::new(),
        [one] => format!(", pad {one}"),
        all => format!(", pads {}", all.join(" and ")),
    };
    let figures = |wanted: Nm| match finding.found {
        Some(found) => format!(": {}, needs {}", mm(found), mm(wanted)),
        None => String::new(),
    };
    let figures = match finding.wanted {
        Some(Limit::AtLeast(wanted) | Limit::AtMost(wanted)) => figures(wanted),
        _ => String::new(),
    };
    format!("{}{pads}{figures}", finding.kind.title())
}
