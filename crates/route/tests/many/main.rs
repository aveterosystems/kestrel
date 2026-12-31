//! Routing several nets together.
//!
//! - `barrels`: as many vias as the current asks for
//! - `crossing`: nets that cross, chosen nets and layers, areas, what cannot be joined, and stopping
//! - `areas`: tracks beside the areas of other nets
//! - `passing`: lines that pass their protection before they go on
//! - `solder`: how far holes stay from the solder pads of their net
//! - `supplies`: the way of a main supply round the board
//! - `fine_pins`: wide tracks to fine pins, what they leave narrow, and pads that are shut in

mod areas;
mod barrels;
#[path = "../common/mod.rs"]
mod common;
mod crossing;
mod fine_pins;
mod passing;
mod solder;
mod supplies;

use std::sync::Arc;

use ecad_check::drc::{Checked, Kind, Progress};
use ecad_model::*;
use ecad_route::{Many, ManyOptions, Watch, route_nets};
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

/// Few goes find an answer on boards this small, and sooner.
fn few() -> ManyOptions {
    ManyOptions {
        tries: 2,
        ..ManyOptions::default()
    }
}

fn routed(board: &Board, options: &ManyOptions) -> Many {
    route_nets(&common::world(board), options, Watch::default()).unwrap()
}

/// The board with all of it laid as one step, and its areas filled again.
fn after(board: &Board, many: &Many) -> Board {
    let mut history = ecad_edit::History::new(board.clone());
    history.apply(&many.command().unwrap()).unwrap();
    with_fills(history.board().clone())
}

fn with_fills(mut board: Board) -> Board {
    let filled = ecad_fill::fill(rules(&board), &Default::default()).unwrap();
    for (n, zone) in Arc::make_mut(&mut board.zones).iter_mut().enumerate() {
        Arc::make_mut(zone).fills = filled.fills(ecad_rules::ItemId::Zone(n as u32));
    }
    board
}

fn rules(board: &Board) -> Rules {
    let none = |_: &Board, _: &Text, _: Option<&Footprint>| Strokes::default();
    Rules::new(board, &DesignSettings::default(), none)
}

/// What the design rule check finds in the copper, but for parts without a courtyard and the like.
fn faults(board: &Board) -> Vec<Kind> {
    let checked = Checked::new(rules(board), &Progress::default()).unwrap();
    let of_copper = [
        Kind::Clearance,
        Kind::Short,
        Kind::TracksCrossing,
        Kind::Unconnected,
        Kind::EdgeClearance,
        Kind::HoleClearance,
        Kind::HoleToHole,
        Kind::DanglingTrack,
        Kind::DanglingVia,
        Kind::TrackWidth,
    ];
    let kinds = checked.findings().into_iter().map(|finding| finding.kind);
    kinds.filter(|kind| of_copper.contains(kind)).collect()
}
