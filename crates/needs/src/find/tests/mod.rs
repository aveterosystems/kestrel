//! Each rule on a small circuit, beside one that looks alike and must not match. `power` holds the rules for
//! supplies and what is at them, `signals` the rest.

mod power;
mod signals;

use ecad_model::{Board, Schematic};

use super::{Findings, find};
use crate::circuit::sketch::board;
use crate::{Ask, PinName, Spot};

fn found(lines: &str) -> (Board, Findings) {
    let board = board(lines);
    let findings = find(&board, &Schematic::default());
    (board, findings)
}

/// What is found of one kind, as text: `C1 U1.VDD` for a part near a pin, and all pins or parts of the others.
fn needs(lines: &str, kind: super::Kind) -> Vec<String> {
    let (board, findings) = found(lines);
    let part = |id: &str| id.trim_start_matches("id-").to_owned();
    let pin = |pin: &PinName| {
        let footprint = board.footprints.iter().find(|f| f.uuid == pin.part);
        let pads = footprint.into_iter().flat_map(|f| f.pads.iter());
        let name = pads
            .filter(|pad| pad.number == pin.number)
            .find_map(|pad| pad.function.clone());
        format!("{}.{}", part(&pin.part), name.unwrap_or_default())
    };
    let spot = |spot: &Spot| match spot {
        Spot::Part(id) => part(id),
        Spot::Pin(name) => pin(name),
    };
    let text = |ask: &Ask| match ask {
        Ask::Near { what, to, .. } => format!("{} {}", spot(what), pin(to)),
        Ask::Loop { pads } | Ask::Order { pads } => pads.iter().map(pin).collect::<Vec<_>>().join(" "),
        Ask::Together { parts } | Ask::SameSide { parts } => {
            parts.iter().map(|p| part(p)).collect::<Vec<_>>().join(" ")
        }
        Ask::Edge { part: id } | Ask::Apart { part: id, .. } => part(id),
    };
    let mut out: Vec<String> = findings
        .needs
        .iter()
        .filter(|need| need.kind == kind)
        .map(|need| text(&need.ask))
        .collect();
    out.sort();
    out
}
