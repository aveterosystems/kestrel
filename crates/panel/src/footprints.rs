//! The footprints the panel adds, written whole into the file: fiducials, tooling holes and rows of mouse bites.
//! They have no ids, which KiCad gives them when it reads the file, and no library, so that its checks look for none.

use ecad_kicad::length;
use ecad_model::{Nm, Point};

/// Copper of a fiducial, and the opening in the mask around it, as KiKit makes them.
const FIDUCIAL: Nm = 1_000_000;
const FIDUCIAL_OPENING: Nm = 2_000_000;
/// The hole of a tooling hole.
pub(crate) const TOOLING_HOLE: Nm = 1_500_000;

/// A fiducial on the top, or on the bottom.
pub(crate) fn fiducial(at: Point, bottom: bool) -> String {
    let (side, mask) = if bottom { ("B.Cu", "B.Mask") } else { ("F.Cu", "F.Mask") };
    let margin = length((FIDUCIAL_OPENING - FIDUCIAL) / 2);
    let size = length(FIDUCIAL);
    footprint(
        "Fiducial",
        at,
        side,
        &format!(
            "(attr smd exclude_from_pos_files exclude_from_bom allow_missing_courtyard)\n\t\t(pad \"\" smd circle (at 0 0) (size {size} {size}) (layers \"{side}\" \"{mask}\") (solder_mask_margin {margin}))"
        ),
    )
}

/// A hole of `size` without plating at each of `holes`, in one footprint at the first. `opened` clears the mask
/// around them, which mouse bites do not need: silkscreen may cross them.
pub(crate) fn holes(name: &str, holes: &[Point], size: Nm, opened: bool) -> String {
    let layers = if opened { "\"*.Cu\" \"*.Mask\"" } else { "\"*.Cu\"" };
    let Some(&at) = holes.first() else { return String::new() };
    let size = length(size);
    let pads: Vec<String> = holes
        .iter()
        .map(|p| {
            let (x, y) = (length(p.x - at.x), length(p.y - at.y));
            format!("(pad \"\" np_thru_hole circle (at {x} {y}) (size {size} {size}) (drill {size}) (layers {layers}))")
        })
        .collect();
    let body = format!(
        "(attr board_only exclude_from_pos_files exclude_from_bom allow_missing_courtyard)\n\t\t{}",
        pads.join("\n\t\t")
    );
    footprint(name, at, "F.Cu", &body)
}

fn footprint(name: &str, at: Point, side: &str, body: &str) -> String {
    format!(
        "(footprint \"{name}\"\n\t\t(layer \"{side}\")\n\t\t(at {} {})\n\t\t{body}\n\t)",
        length(at.x),
        length(at.y)
    )
}
