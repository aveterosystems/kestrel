//! What has to be right with a made part before it is taken: a pad for every pin and a pin for every pad, a courtyard,
//! and pads as far apart, holes as large and rings as wide as the board asks for.

use std::sync::Arc;

use ecad_check::drc::{Checked, Finding, Kind, Limit, Progress};
use ecad_check::footprint::Subject;
use ecad_model::{Board, DesignSettings, Footprint, NetClass, Nm, Pad, SymbolDef};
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
/// least, by its net classes, and what the land pattern of a datasheet has on purpose.
pub(super) fn footprint(made: &Footprint, board: &Board, is_drawn: bool) -> Result<Vec<String>, String> {
    let is_meant = |subjects: &[Subject]| match subjects {
        [Subject::Pad(a), Subject::Pad(b)] => is_drawn && is_one_place(&made.pads[*a], &made.pads[*b]),
        _ => false,
    };
    let wrong = ecad_check::footprint::check(made, &plain_layers());
    let (double, wrong): (Vec<_>, Vec<_>) = wrong.into_iter().partition(|finding| is_meant(&finding.subjects));
    if !wrong.is_empty() {
        return Err(listed(wrong.into_iter().map(|finding| finding.text), 5));
    }
    let mut notes = Vec::new();
    if !double.is_empty() {
        let texts = double.into_iter().map(|finding| finding.text.replace(" overlap.", ""));
        notes.push(format!(
            "In one place, so they have to be on one net: {}",
            listed(texts, 5)
        ));
    }
    let least = NetClass {
        clearance: Some(board.limits.clearance.unwrap_or(0)),
        ..NetClass::default()
    };
    // A locating peg stands where the maker has it, however near the pads.
    let (pegs, broken): (Vec<_>, Vec<_>) = against(made, board, least)
        .into_iter()
        .partition(|(kind, _)| is_drawn && *kind == Kind::HoleClearance);
    if !broken.is_empty() {
        return Err(format!(
            "The board doesn't allow this footprint. {}. Look at the figures again.",
            listed(broken.into_iter().map(|(_, text)| text), 5)
        ));
    }
    if !pegs.is_empty() {
        notes.push(format!(
            "The land pattern has less than the board's limit, which its maker may allow: {}",
            listed(pegs.iter().map(|(_, text)| text), 5)
        ));
    }
    let usual = board.classes.first().cloned().unwrap_or_default();
    let mut tight = against(made, board, usual);
    tight.retain(|one| !pegs.contains(one));
    if !tight.is_empty() {
        notes.push(format!(
            "Closer than the Default class has it, so its nets need a class with less clearance: {}",
            listed(tight.into_iter().map(|(_, text)| text), 5)
        ));
    }
    Ok(notes)
}

/// Whether two pads are one piece of copper with two numbers, as A1 and B12 of a USB-C socket often are.
fn is_one_place(a: &Pad, b: &Pad) -> bool {
    (a.at, a.size, a.angle, &a.shape, a.drill) == (b.at, b.size, b.angle, &b.shape, b.drill)
}

/// What the design rules find on a board with nothing but this footprint.
fn against(footprint: &Footprint, board: &Board, class: NetClass) -> Vec<(Kind, String)> {
    let bench = Bench::new(None, Some(footprint)).board;
    let bench = Board {
        limits: board.limits.clone(),
        classes: Arc::new(vec![class]),
        ..bench
    };
    let rules = Rules::new(&bench, &DesignSettings::default(), strokes_of);
    let checked = Checked::new(rules, &Progress::default());
    let findings = checked.map(|checked| checked.findings()).unwrap_or_default();
    let is_double = |finding: &Finding| match &finding.items[..] {
        [ItemId::Pad(_, a), ItemId::Pad(_, b)] => {
            is_one_place(&footprint.pads[*a as usize], &footprint.pads[*b as usize])
        }
        _ => false,
    };
    let own = findings
        .iter()
        .filter(|finding| OWN.contains(&finding.kind) && !is_double(finding));
    own.map(|finding| (finding.kind, words(finding, footprint))).collect()
}

/// Such as "Copper clearance, pads 3 and 4: 0.1 mm, needs 0.15 mm".
fn words(finding: &Finding, footprint: &Footprint) -> String {
    let number = |item: &ItemId| match item {
        ItemId::Pad(_, pad) => footprint.pads.get(*pad as usize).map(|pad| match &*pad.number {
            "" => "without a number",
            number => number,
        }),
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
