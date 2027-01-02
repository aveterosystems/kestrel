//! Which parts move, and which move together.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use ecad_edit::{Groups, Item};
use ecad_model::*;
use ecad_rules::{BoardEdge, Rules, item::ItemId, shape};

use crate::request::{Request, Which};

/// Parts that keep their places to each other, and whether they move.
#[derive(Clone)]
pub(crate) struct Unit {
    pub parts: Vec<u32>,
    pub moves: bool,
    /// Whether it may be turned.
    pub turns: bool,
    /// Other ways that its parts can stand to each other, each on a board of its own.
    pub shapes: Vec<Arc<Rules>>,
}

impl Unit {
    /// A part by itself that goes anywhere.
    pub fn of(part: u32) -> Self {
        Self {
            parts: vec![part],
            moves: true,
            turns: true,
            shapes: Vec::new(),
        }
    }
}

/// The parts of a board as they move, without those that stay beside it.
pub(crate) fn units(request: &Request, edge: &BoardEdge) -> Vec<Unit> {
    let board = request.rules.board();
    let groups = Groups::on(board);
    let mut units: BTreeMap<(bool, u32), Vec<u32>> = BTreeMap::new();
    for part in 0..board.footprints.len() as u32 {
        let key = groups.outermost(Item::Footprint(part), None);
        units
            .entry(key.map_or((false, part), |group| (true, group)))
            .or_default()
            .push(part);
    }
    let kept: HashSet<u32> = request.keep.iter().copied().collect();
    let chosen: HashSet<u32> = match &request.which {
        Which::Parts(parts) => parts.iter().copied().collect(),
        _ => HashSet::new(),
    };
    let is_beside = |part: u32| !is_on(request.rules, edge, part);
    let may_move = |part: u32| {
        let f = &board.footprints[part as usize];
        let wanted = match request.which {
            Which::All => is_beside(part) || !is_hole(f) && f.pads.iter().any(|p| is_joined(board, p)),
            Which::Parts(_) => chosen.contains(&part),
            Which::Outside => is_beside(part),
        };
        let stays = kept.contains(&part) || request.keep_connectors && is_connector(f) && !is_beside(part);
        wanted && !stays && !groups.is_locked(Item::Footprint(part))
    };
    // Something in a group that the board does not show would be left behind.
    let is_whole = |parts: &[u32]| {
        let around = groups.around(Item::Footprint(parts[0]));
        !around.iter().any(|&g| groups.get(g).is_some_and(|g| g.has_more))
    };
    let units = units.into_values().map(|parts| Unit {
        moves: is_whole(&parts) && parts.iter().all(|&part| may_move(part)),
        turns: true,
        shapes: Vec::new(),
        parts,
    });
    units
        .filter(|unit| unit.moves || !unit.parts.iter().all(|&part| is_beside(part)))
        .collect()
}

/// Whether some of a part is on the board.
fn is_on(rules: &Rules, edge: &BoardEdge, part: u32) -> bool {
    let Some(ecad_rules::Item::Footprint(f)) = ItemId::Footprint(part).find(rules.board()) else {
        return false;
    };
    let body = ecad_edit::body(rules.board(), Item::Footprint(part));
    let corners = [
        body.min,
        Point::new(body.max.x, body.min.y),
        body.max,
        Point::new(body.min.x, body.max.y),
    ];
    let body = shape::Outline::new(vec![shape::Part::area(vec![corners.to_vec()], 0.0)]);
    edge.contains(f.place.at) == Some(true) || edge.has(&body)
}

fn is_joined(board: &Board, pad: &Pad) -> bool {
    pad.net != NetId::NONE && !board.is_unconnected(pad.net)
}

/// Whether it is there for a screw, whose place the case decides: by its library, or a single hole as wide as the
/// smallest usual screw, M2, without a name of its own.
pub fn is_hole(f: &Footprint) -> bool {
    let is_wide = |pad: &Pad| pad.drill.is_some_and(|(width, height)| width.min(height) >= 2_000_000);
    let is_unnamed = matches!(
        f.reference().trim_end_matches(|c: char| c.is_ascii_digit()),
        "" | "H" | "MH"
    );
    f.library.contains("MountingHole") || is_unnamed && matches!(&*f.pads, [pad] if is_wide(pad))
}

/// Whether people plug something into it, by its library or its reference. A jumper is often a pin header as well, but
/// belongs with the circuit that it sets.
pub fn is_connector(f: &Footprint) -> bool {
    let library = f.library.split(':').next().unwrap_or("");
    let letters: String = f.reference().chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let is_named = || {
        ["Connector", "TerminalBlock"]
            .iter()
            .any(|word| library.starts_with(word))
    };
    letters != "JP" && is_named() || ["J", "P", "CN", "CON", "USB"].contains(&&*letters)
}
