//! How a new copper area joins the pads of small parts with two ends. Wide spokes, or solid copper, take the heat from
//! one end, so its solder melts later and the part stands up on the other.

use ecad_model::{Board, MM, NetId, Nm, PadJoin, Rect, Zone};
use ecad_rules::is_small_with_two_ends;

use super::Command;

/// The spokes such pads get, unless the area has thinner ones or its copper may not be this narrow.
const SPOKES: Nm = MM / 4;

/// The changes that give the pads in and round an area narrow spokes. What a pad or footprint says itself stays, and so
/// does what the project's rules say, which a pad's own setting would override.
pub fn join_gently(board: &Board, zone: &Zone) -> Vec<Command> {
    if zone.net == NetId::NONE || zone.keepout.is_some() {
        return Vec::new();
    }
    let extent = Rect::around(zone.outline.iter().flatten().copied());
    let rules = board.custom_rules.as_deref().unwrap_or_default();
    let width = SPOKES.max(zone.min_width);
    let is_wide = width < zone.spoke_width && !rules.contains("thermal_spoke_width");
    let is_solid = zone.join == PadJoin::SpokesOnHoles && !rules.contains("zone_connection");
    let (mut spoked, mut narrowed) = (Vec::new(), Vec::new());
    for (n, part) in (0..).zip(board.footprints.iter()) {
        if !is_small_with_two_ends(part) {
            continue;
        }
        for (k, pad) in (0..).zip(&part.pads) {
            let reach = pad.size.0.max(pad.size.1) / 2;
            let is_on_it = zone.layers.iter().any(|layer| pad.layers.contains(layer));
            let around = Rect::around([part.place.apply(pad.at)]).grown(reach);
            if pad.net != zone.net || !is_on_it || !around.intersects(&extent) {
                continue;
            }
            let own = pad.joining.join.or(part.pad_join);
            if is_solid && own.is_none() {
                spoked.push((n, k));
            }
            if is_wide && pad.joining.spoke_width.is_none() {
                narrowed.push((n, k));
            }
        }
    }
    let spoked = (!spoked.is_empty()).then(|| Command::JoinPads(spoked, Some(PadJoin::Spokes)));
    let narrowed = (!narrowed.is_empty()).then(|| Command::PadSpokes(narrowed, Some(width)));
    spoked.into_iter().chain(narrowed).collect()
}
