//! Bringing a schematic up to date with its board, which KiCad calls back annotation.
//!
//! [`list`] turns what [`compare`](ecad_check::parity::compare) finds into changes to the schematic: references
//! given on the board, values, footprints, and units whose nets were swapped there. Each is a [`Proposal`] whose
//! [`Proposal::back`] says what it does. [`plan`] carries out the accepted ones, to be kept as one step.
//!
//! - `renamed`: nets that only have another name, which are left out.
//! - `swaps`: units and pins whose nets were swapped on the board, ported from KiCad.
//! - `sentences`: how a change to the schematic reads.

mod renamed;
mod sentences;
mod swaps;

use std::collections::BTreeMap;

use ecad_check::parity::{Change, Difference};
use ecad_edit::schematic::{Command, Error, FieldSetting, Outcome, Setting, SheetItem};
use ecad_model::{Board, Schematic};

use crate::Proposal;

/// What a change does to the schematic. The symbols are those of [`Difference::symbols`].
#[derive(Clone, Debug, PartialEq)]
pub enum Back {
    /// Every unit of the part gets the reference of its footprint.
    Reference(String),
    Value(String),
    /// The footprint as library and name.
    Footprint(String),
    /// The two symbols take each other's units.
    SwapUnits,
}

/// Every difference as a change to the schematic, sorted by kind. `differences` must have been found with
/// [`Match::Links`](ecad_check::parity::Match::Links), so that parts keep their footprints under new references.
pub fn list(differences: Vec<Difference>, schematic: &Schematic, board: &Board) -> Vec<Proposal> {
    let renamed = renamed::only_renamed(board, &differences);
    let mut nets: BTreeMap<usize, Vec<Difference>> = BTreeMap::new();
    let mut all = vec![];
    for difference in differences {
        if let (Change::MoveToNet { pad, .. }, Some(at)) = (&difference.change, difference.footprint)
            && renamed.contains(&(at, *pad))
        {
            continue;
        }
        let footprint = difference.footprint.and_then(|at| board.footprints.get(at));
        let back = match (&difference.change, footprint) {
            (Change::MoveToNet { .. }, Some(_)) if difference.part.is_some() => {
                nets.entry(difference.footprint.unwrap_or_default())
                    .or_default()
                    .push(difference);
                continue;
            }
            (Change::Rename(_), Some(f)) => Back::Reference(f.reference().to_owned()),
            (Change::SetValue(_), Some(f)) => Back::Value(value(f.value())),
            (Change::Replace(_), Some(f)) if !f.library.is_empty() => Back::Footprint(f.library.to_string()),
            (Change::Remove | Change::RemoveRepeated(_), Some(_)) => {
                all.push(sentences::not_in_schematic(difference, board));
                continue;
            }
            _ => continue,
        };
        all.push(sentences::proposal(difference, back));
    }
    for (at, differences) in nets {
        all.extend(swaps::swaps(differences, schematic, board, at));
    }
    all.sort_by_key(|p| p.kind);
    all
}

/// The schematic after the accepted changes, as one outcome after another, for
/// [`History::apply_as_one`](ecad_edit::schematic::History::apply_as_one). Changes that have an obstacle or that are
/// not of the schematic are left out.
pub fn plan(schematic: &Schematic, accepted: &[Proposal]) -> Result<Vec<Outcome>, Error> {
    let mut outcomes: Vec<Outcome> = vec![];
    for proposal in accepted.iter().filter(|p| p.obstacle.is_none()) {
        // Units that were swapped before are where the next swap begins.
        let before = outcomes.last().map_or(schematic, |o| &o.schematic).clone();
        for command in commands(&before, proposal) {
            let now = outcomes.last().map_or(&before, |o| &o.schematic);
            outcomes.push(command.on(now)?);
        }
    }
    Ok(outcomes)
}

/// The commands that carry out one change.
fn commands(schematic: &Schematic, proposal: &Proposal) -> Vec<Command> {
    let symbols = &proposal.difference.symbols;
    let item = |&(instance, item): &(u32, _)| {
        let sheet = schematic.instances.get(instance as usize)?.sheet as u32;
        Some((SheetItem { sheet, item }, instance as usize))
    };
    let items: Vec<(SheetItem, usize)> = symbols.iter().filter_map(item).collect();
    let set = |items: Vec<SheetItem>, to: Setting| Command::Set { items, to };
    let field = |name: &str, to: &str| Setting::Field {
        name: name.into(),
        to: FieldSetting::Value(to.into()),
    };
    let all = || items.iter().map(|(item, _)| *item).collect::<Vec<_>>();
    match &proposal.back {
        Some(Back::Reference(to)) => {
            let to = |on| Setting::Reference {
                to: to.as_str().into(),
                on: Some(on),
            };
            items.iter().map(|&(item, on)| set(vec![item], to(on))).collect()
        }
        Some(Back::Value(to)) => vec![set(all(), field("Value", to))],
        Some(Back::Footprint(to)) => vec![set(all(), field("Footprint", to))],
        Some(Back::SwapUnits) => swaps::swap_units(schematic, &items),
        None => vec![],
    }
}

/// A value as the schematic has it. KiCad writes `~` on the board for a part without one.
fn value(on_board: &str) -> String {
    if on_board == "~" {
        String::new()
    } else {
        on_board.to_owned()
    }
}
