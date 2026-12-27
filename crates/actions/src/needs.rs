//! What the circuit needs of its layout, in words.

use ecad_model::{Board, Nm, Schematic};
use ecad_needs::{Ask, Corrections, Judgement, Measured, Need, Origin, PinName, Spot, find, merge, part_with};

use crate::words::{listed, mm, trimmed};

/// All that a circuit needs of its layout, the most certain first: what is found, below what documents and the user say
/// of it. It takes a while on a large design.
pub fn needs_of(board: &Board, schematic: &Schematic) -> Vec<Need> {
    let mut needs = merge(&find(board, schematic).needs, &Corrections::on(board));
    needs.sort_by_key(|need| std::cmp::Reverse(need.sure));
    needs
}

/// Whether the layout doesn't give it. Where nobody gave a figure it can't be said.
pub fn is_missed(judged: &Judgement) -> bool {
    judged.met == Some(false)
}

/// Such as "C4 is 6.2 mm from U2.4, and needs at most 3 mm".
pub fn short(board: &Board, need: &Need, judged: &Judgement) -> String {
    let part = |id: &str| part_with(board, id).map_or("a part", |at| board.footprints[at].reference());
    let pin = |pin: &PinName| format!("{}.{}", part(&pin.part), pin.number);
    let spot = |spot: &Spot| match spot {
        Spot::Part(id) => part(id).to_owned(),
        Spot::Pin(name) => pin(name),
    };
    let pins = |all: &[PinName]| listed(all.iter().map(pin), 8);
    let parts = |all: &[std::sync::Arc<str>]| listed(all.iter().map(|id| part(id)), 8);
    let measured = &judged.measured;
    match &need.ask {
        Ask::Near { what, to, limit, .. } => {
            let limit = limit.map_or("as close as possible".to_owned(), |limit| {
                format!("at most {}", mm(limit))
            });
            format!(
                "{} is {} from {}, and needs {limit}",
                spot(what),
                figure(measured),
                pin(to)
            )
        }
        Ask::Loop { pads } => format!(
            "The current loop {} is {}, and needs to be small",
            pins(pads),
            figure(measured)
        ),
        Ask::Order { pads } => format!("The signal passes {}: {}", pins(pads), figure(measured)),
        Ask::Together { parts: all } => format!("{} belong together: {}", parts(all), figure(measured)),
        Ask::Edge { part: id } => format!("{} belongs at the board edge: {} away", part(id), figure(measured)),
        Ask::Apart { part: id, from, least } => {
            let from = from.as_ref().map_or("other parts", |other| part(other));
            format!(
                "{} is {} from {from}, and needs at least {}",
                part(id),
                figure(measured),
                mm(*least)
            )
        }
        Ask::SameSide { parts: all } => format!("{} belong on one side: {}", parts(all), figure(measured)),
    }
}

/// The same with why, and who says so.
pub fn whole(board: &Board, need: &Need, judged: &Judgement) -> String {
    let source = match &need.origin {
        Origin::Found(None) => "rule of thumb".to_owned(),
        Origin::Found(Some(rule)) => format!("{}, {}, page {}", rule.title, rule.number, rule.page),
        Origin::Document(of) => format!("{}, page {}", of.title, of.page),
        Origin::User => "the user".to_owned(),
    };
    let sure = match need.sure {
        ecad_needs::Sure::Unsure => " Not certain.",
        _ => "",
    };
    let short = short(board, need, judged);
    format!("{short}. {}{sure} Source: {source}.", need.reason)
}

fn figure(measured: &Measured) -> String {
    match measured {
        // A hundredth is finer than parts are placed.
        Measured::Gap(gap) => mm((*gap as Nm + 5_000) / 10_000 * 10_000),
        Measured::Loop { area, .. } => format!("{} mm²", trimmed(*area, 1)),
        Measured::Order { in_order: true, .. } => "in order".to_owned(),
        Measured::Order { in_order: false, .. } => "not in this order".to_owned(),
        Measured::Sides { same: true } => "they are".to_owned(),
        Measured::Sides { same: false } => "they aren't".to_owned(),
        Measured::Missing => "missing".to_owned(),
    }
}
