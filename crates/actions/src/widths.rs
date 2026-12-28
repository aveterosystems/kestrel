//! The width of a track, and the gap of a pair, that give an impedance on a layer of the board, by the field solver of
//! `ecad_sim`.

use std::ops::RangeInclusive;

use crate::kinds::areas::CLEARANCE;
use ecad_model::{Board, CopperUse, LayerId, LayerKind, MM, NetId, Nm};
use ecad_rules::usual_class;
use ecad_sim::{
    Problem,
    impedance::{Arrangement, Found, Limits, Line, Stackup, find_width, find_width_and_gap},
};

/// The impedances that a width can be asked for by, in ohms.
pub const OHMS: RangeInclusive<f64> = 10.0..=300.0;
/// The widest track and gap that are looked at.
const WIDEST: Nm = 5 * MM;
const FURTHEST: Nm = MM;
/// The thinnest track and gap most makers can etch, for boards whose rules ask for nothing.
const THINNEST: Nm = 75_000;

/// The width on a layer for an impedance, and the smallest gap that goes with it for a pair. Ground on the same layer
/// counts: at the clearance of its areas or, on an outer layer without one, at that of the ground poured there later,
/// which would lower the impedance of tracks that are laid by then. An error says what the board lacks, or that no width gives it.
pub fn sized(board: &Board, layer: LayerId, ohms: f64, paired: bool, clearance: Option<Nm>) -> Result<Found, String> {
    let stack = Stackup::new(board).map_err(|why| why.first().map_or(String::new(), |why| why.text.clone()))?;
    let (planes, limits) = (planes(board, layer), limits(board, clearance));
    if planes.is_empty() {
        return Err("No other layer for the return current.".into());
    }
    let (width, gap) = (*limits.width.start(), *limits.gap.start());
    let line = match paired {
        true => Line::pair(layer, width, gap, &planes),
        false => Line::single(layer, width, &planes),
    };
    let areas = board
        .zones
        .iter()
        .filter(|zone| zone.keepout.is_none() && zone.net != NetId::NONE);
    let on_it = areas.filter(|zone| zone.layers.contains(layer));
    let is_outer = [board.copper().next(), board.copper().last()].contains(&Some(layer));
    let later = is_outer.then_some(CLEARANCE);
    let line = Line {
        beside: on_it
            .map(|zone| zone.clearance)
            .max()
            .or(later)
            .map(|space| space.max(gap)),
        ..line
    };
    fitting(&stack, &line, ohms, None, &limits).map_err(|why| why.text)
}

/// The line like this one that has the impedance. A pair without a gap to keep is as tight as it can be.
pub fn fitting(stack: &Stackup, line: &Line, ohms: f64, gap: Option<Nm>, limits: &Limits) -> Result<Found, Problem> {
    match (line.arrangement, gap) {
        (Arrangement::Pair { .. }, None) => find_width_and_gap(stack, line, ohms, limits),
        _ => find_width(stack, line, ohms, limits.width.clone()),
    }
}

/// What the rules of the board allow, and the clearance of a net's class. Without one, KiCad's usual clearance counts.
pub fn limits(board: &Board, clearance: Option<Nm>) -> Limits {
    let least = |all: [Option<Nm>; 2]| all.into_iter().flatten().filter(|v| *v > 0).max().unwrap_or(THINNEST);
    let width = least([board.limits.track_width, None]).min(WIDEST);
    let gap = least([board.limits.clearance, clearance.or(usual_class().clearance)]).min(FURTHEST);
    Limits {
        width: width..=WIDEST,
        gap: gap..=FURTHEST,
    }
}

/// The nearest layer above and below that is there for ground or power, or simply the nearest ones. A layer marked as
/// a plane is one, whatever has been poured on it so far.
pub fn planes(board: &Board, layer: LayerId) -> Vec<LayerId> {
    let copper: Vec<LayerId> = board.copper().collect();
    let Some(at) = copper.iter().position(|other| *other == layer) else {
        return Vec::new();
    };
    let plane = |i: &usize| (1..copper.len().saturating_sub(1)).contains(i) && is_plane(board, copper[*i]);
    let (above, below) = ((0..at).rev(), at + 1..copper.len());
    let nearest = [above.clone().find(plane), below.clone().find(plane)];
    let mut found: Vec<usize> = nearest.into_iter().flatten().collect();
    if found.is_empty() {
        found = above.take(1).chain(below.take(1)).collect();
    }
    found.into_iter().map(|i| copper[i]).collect()
}

/// Whether an inner layer is there for ground or power: by its use or its title, or by an area on it.
fn is_plane(board: &Board, layer: LayerId) -> bool {
    let Some(about) = board.layers.get(layer.0 as usize) else {
        return false;
    };
    let by_title = |title: &str| title.contains("Ground") || title.contains("Power");
    let mut areas = board
        .zones
        .iter()
        .filter(|zone| zone.keepout.is_none() && zone.net != NetId::NONE);
    match &about.title {
        _ if about.kind == LayerKind::Copper(CopperUse::Power) => true,
        Some(title) => by_title(title),
        None => areas.any(|zone| zone.layers.contains(layer)),
    }
}
