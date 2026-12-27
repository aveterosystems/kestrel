//! Fanning out a part: a short track and a via for each pad, and ways out from under it.

use std::{collections::BTreeMap, sync::Arc};

use ecad_model::{LayerId, Via, ViaSpan};
use ecad_route::{
    Direction, FanoutOptions, Pattern, fan_out,
    fanout::{Fanned, Fanout},
};
use ecad_rules::Rules;
use serde_json::json;

use crate::{Action, Done, Kind, Run, given::Given, names};

pub(crate) const KIND: Kind = Kind {
    name: "fan_out",
    about: "Gives each pad of a part a short track and a via, as a BGA or a dense connector needs before routing. With \
            escape layers it also carries the nets out from under the part.",
    takes: || {
        json!({
            "part": { "type": "string" },
            "pads": { "type": "array", "items": { "type": "string" },
                "description": "Usual: all that have a net." },
            "escape": { "type": "array", "items": { "type": "string" },
                "description": "Copper layers to carry the nets out on." },
            "in_pad": { "type": "boolean", "description": "Vias in the pads, which have to be made filled and capped." },
            "inward": { "type": "boolean", "description": "Vias towards the middle of the part." },
        })
    },
    needs: &["part"],
    verbs: ("Fanning out", "Fanned out", "Couldn't fan out"),
    object: "a part",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let part = given.names("part")?.first().copied().unwrap_or_default();
    let through = given.board.through_span().or(given.board.spans.first().copied());
    Ok(Action::FanOut {
        part: names::part(given.board, part)?,
        options: FanoutOptions {
            pads: given.names("pads")?.into_iter().map(Arc::from).collect(),
            direction: match given.is_on("inward", false)? {
                true => Direction::Inward,
                false => Direction::Outward,
            },
            pattern: match given.is_on("in_pad", false)? {
                true => Pattern::InPad,
                false => Pattern::DogBone,
            },
            via: through.unwrap_or(ViaSpan {
                layers: (LayerId(0), LayerId(0)),
                is_micro: false,
            }),
            size: Some((0, 0)),
            escape: given.layers("escape")?,
        },
    })
}

pub(crate) fn run(part: usize, options: &FanoutOptions, run: &Run) -> Result<Done, String> {
    let fanout = fan_out(run.world, part, options).map_err(|why| why.to_string())?;
    let reference = run
        .world
        .board()
        .footprints
        .get(part)
        .map_or("", |part| part.reference());
    let said = said(&fanout, reference) + &in_pads(run.world.rules(), &fanout.laid.vias);
    Ok(Done::new(fanout.command(), said))
}

/// Such as "Fanned out 617 of 784 pads of IC14, 280 escaped. Not fanned out: 162 on single-pin nets."
fn said(fanout: &Fanout, reference: &str) -> String {
    let (fanned, asked) = (fanout.fanned(), fanout.pads.len());
    let escapes: Vec<_> = fanout
        .pads
        .iter()
        .filter_map(|pad| match pad.outcome {
            Ok(Fanned {
                escape: Some(escape), ..
            }) => Some(escape),
            _ => None,
        })
        .collect();
    let out = escapes.iter().filter(|escape| escape.is_ok()).count();
    let mut words = match fanned {
        0 => format!("Couldn't fan out any pads of {reference}."),
        _ if escapes.is_empty() => format!("Fanned out {fanned} of {asked} pads of {reference}."),
        _ => format!("Fanned out {fanned} of {asked} pads of {reference}, {out} escaped."),
    };
    let not_fanned = counted(
        fanout
            .pads
            .iter()
            .filter_map(|pad| pad.outcome.err().map(|why| why.to_string())),
    );
    let not_out = counted(
        escapes
            .iter()
            .filter_map(|escape| escape.err().map(|why| why.to_string())),
    );
    for (name, list) in [("Not fanned out", not_fanned), ("Not escaped", not_out)] {
        if !list.is_empty() {
            words.push_str(&format!(" {name}: {list}."));
        }
    }
    words
}

/// What vias in soldered pads ask of the board's maker, as solder runs down their holes otherwise.
fn in_pads(rules: &Rules, vias: &[Via]) -> String {
    let in_pad: Vec<bool> = vias
        .iter()
        .filter_map(|via| Some(rules.pads_of_via(via).first()?.is_filled_and_capped))
        .collect();
    let count = match in_pad.len() {
        0 => return String::new(),
        1 => "1 via is in a pad".to_owned(),
        count => format!("{count} vias are in pads"),
    };
    match in_pad.iter().all(|is_filled_and_capped| *is_filled_and_capped) {
        true => format!(" {count}, filled and capped (IPC-4761 type VII), an extra step in making the board."),
        false => format!(
            " {count} and not set to be filled and capped (IPC-4761 type VII). Have that done, an extra step in making \
             the board, or solder runs down the holes."
        ),
    }
}

/// "162 on single-pin nets, 5 without room for a via", the most first.
fn counted(reasons: impl Iterator<Item = String>) -> String {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for reason in reasons {
        *count.entry(reason).or_insert(0) += 1;
    }
    let mut list: Vec<(String, usize)> = count.into_iter().collect();
    list.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let parts: Vec<String> = list.into_iter().map(|(reason, n)| format!("{n} {reason}")).collect();
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::{LayerId, NetId, Point};
    use ecad_route::fanout::{NotEscaped, NotFanned, PadFanout};

    fn pad(outcome: Result<Fanned, NotFanned>) -> PadFanout {
        PadFanout {
            number: "A1".into(),
            net: NetId(1),
            outcome,
        }
    }

    fn fanned(escape: Option<Result<LayerId, NotEscaped>>) -> Result<Fanned, NotFanned> {
        Ok(Fanned {
            via: Point::default(),
            in_pad: false,
            escape,
        })
    }

    #[test]
    fn says_how_many_and_why_not_the_rest() {
        let fanout = Fanout {
            pads: vec![
                pad(fanned(Some(Ok(LayerId(2))))),
                pad(fanned(Some(Err(NotEscaped::NoWay)))),
                pad(Err(NotFanned::AloneOnNet)),
                pad(Err(NotFanned::AloneOnNet)),
                pad(Err(NotFanned::NoRoom)),
            ],
            ..Fanout::default()
        };
        assert_eq!(
            said(&fanout, "U1"),
            "Fanned out 2 of 5 pads of U1, 1 escaped. Not fanned out: 2 on single-pin nets, \
             1 without room for a via. Not escaped: 1 with no escape route."
        );
    }

    #[test]
    fn says_so_when_nothing_could_be_fanned_out() {
        let fanout = Fanout {
            pads: vec![pad(Err(NotFanned::NoNet))],
            ..Fanout::default()
        };
        assert_eq!(
            said(&fanout, "J1"),
            "Couldn't fan out any pads of J1. Not fanned out: 1 without a net."
        );
    }
}
