//! What became of the pads of a fanout, in a sentence or two.

use std::collections::BTreeMap;

use ecad_route::fanout::{Fanned, Fanout};

/// Such as "Fanned out 617 of 784 pads of IC14, 280 carried out. Not fanned out: 162 alone on their net."
pub(super) fn of(fanout: &Fanout, reference: &str) -> String {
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
        0 => format!("No pad of {reference} could be fanned out."),
        _ if escapes.is_empty() => format!("Fanned out {fanned} of {asked} pads of {reference}."),
        _ => format!("Fanned out {fanned} of {asked} pads of {reference}, {out} carried out."),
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
    for (name, list) in [("Not fanned out", not_fanned), ("Not carried out", not_out)] {
        if !list.is_empty() {
            words.push_str(&format!(" {name}: {list}."));
        }
    }
    words
}

/// "162 alone on their net, 5 without room for a via", the most first.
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
            of(&fanout, "U1"),
            "Fanned out 2 of 5 pads of U1, 1 carried out. Not fanned out: 2 alone on their net, \
             1 without room for a via. Not carried out: 1 without a way out."
        );
    }

    #[test]
    fn says_so_when_nothing_could_be_fanned_out() {
        let fanout = Fanout {
            pads: vec![pad(Err(NotFanned::NoNet))],
            ..Fanout::default()
        };
        assert_eq!(
            of(&fanout, "J1"),
            "No pad of J1 could be fanned out. Not fanned out: 1 without a net."
        );
    }
}
