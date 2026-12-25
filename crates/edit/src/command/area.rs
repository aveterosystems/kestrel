//! How a copper area is filled, and what a rule area keeps out, as far as each can be changed on its own.

use ecad_model::*;

use super::Error;
use super::draft::Draft;

/// A property of a copper area or a rule area and its new value.
#[derive(Clone, Debug, PartialEq)]
pub enum AreaSetting {
    /// To copper of other nets, where no rule asks for more.
    Clearance(Nm),
    /// No part of the copper is narrower.
    SmallestWidth(Nm),
    Join(PadJoin),
    /// Between a pad and the copper round it, bridged by the spokes.
    SpokeGap(Nm),
    SpokeWidth(Nm),
    /// Areas with a greater one are filled first, and the others keep away from them.
    Priority(u32),
    Style(PourStyle),
    Corners(Corners),
    Islands(Islands),
    /// Of a rule area alone.
    Forbids(Keepout),
    /// Every copper layer the area is on. Copper on the others goes.
    Layers(LayerSet),
}

/// The bounds KiCad keeps to.
const NARROWEST: Nm = MM / 40;
const FARTHEST: Nm = 500 * MM;

/// Changes an area. False when it does not have the setting: a rule area has no copper, and a copper area forbids
/// nothing.
pub(super) fn set_area(draft: &mut Draft, area: u32, to: &AreaSetting) -> Result<bool, Error> {
    let mut zone = (*draft.board.zones[area as usize]).clone();
    match (to, zone.keepout.is_some()) {
        (AreaSetting::Forbids(keepout), true) => zone.keepout = Some(*keepout),
        (AreaSetting::Layers(layers), _) => set_layers(&draft.board, &mut zone, *layers)?,
        (AreaSetting::Forbids(_), false) | (_, true) => return Ok(false),
        (AreaSetting::Clearance(clearance), _) => zone.clearance = *clearance,
        (AreaSetting::SmallestWidth(width), _) => zone.min_width = *width,
        (AreaSetting::Join(join), _) => zone.join = *join,
        (AreaSetting::SpokeGap(gap), _) => zone.spoke_gap = *gap,
        (AreaSetting::SpokeWidth(width), _) => zone.spoke_width = *width,
        (AreaSetting::Priority(priority), _) => zone.priority = *priority,
        (AreaSetting::Style(style), _) => zone.pour.style = style.clone(),
        (AreaSetting::Corners(corners), _) => zone.pour.corners = *corners,
        (AreaSetting::Islands(islands), _) => zone.pour.islands = *islands,
    }
    // A rule area has no copper, so how it would be filled is never asked.
    if zone.keepout.is_none() {
        check(&zone)?;
    }
    *draft.zone(area) = zone;
    Ok(true)
}

fn set_layers(board: &Board, zone: &mut Zone, layers: LayerSet) -> Result<(), Error> {
    let copper = board.copper().collect::<LayerSet>();
    if layers == LayerSet::default() || layers.iter().any(|l| !copper.contains(l)) {
        return Err(Error::Unfit("An area needs one or more copper layers."));
    }
    zone.layers = layers;
    zone.fills.retain(|fill| layers.contains(fill.layer));
    Ok(())
}

fn check(zone: &Zone) -> Result<(), Error> {
    let fits = |length: Nm| (0..=FARTHEST).contains(&length);
    if !fits(zone.clearance) || !fits(zone.spoke_gap) {
        return Err(Error::Unfit("A distance has to be between 0 and 500 mm."));
    }
    if !(NARROWEST..=FARTHEST).contains(&zone.min_width) {
        return Err(Error::Unfit("The smallest width has to be 0.025 mm or more."));
    }
    let has_spokes = matches!(zone.join, PadJoin::Spokes | PadJoin::SpokesOnHoles);
    if has_spokes && !(zone.min_width..=FARTHEST).contains(&zone.spoke_width) {
        return Err(Error::Unfit(
            "Spokes cannot be narrower than the smallest width of the area.",
        ));
    }
    if let PourStyle::Hatched(hatch) = &zone.pour.style
        && (hatch.width < zone.min_width || hatch.gap < zone.min_width)
    {
        return Err(Error::Unfit(
            "The lines and gaps of a hatch cannot be narrower than the smallest width of the area.",
        ));
    }
    match zone.pour.corners {
        Corners::Chamfer(size) | Corners::Fillet(size) if !fits(size) => {
            Err(Error::Unfit("A distance has to be between 0 and 500 mm."))
        }
        _ => Ok(()),
    }
}
