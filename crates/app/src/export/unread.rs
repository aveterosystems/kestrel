//! What the files will lack, as it was not read of the board, in plain words.

use ecad_kicad::{Note, NoteKind};

use crate::design::Design;

/// Words of KiCad's files that make no difference to the files of a maker: what copper areas are filled again by, as
/// their copper itself is in the file, what only checks and simulations go by, and what is only for
/// editing, as pictures to draw over are.
const HARMLESS: [&str; 39] = [
    "allow_missing_courtyard",
    "allow_soldermask_bridges",
    "allow_soldermask_bridges_in_footprints",
    "component_classes",
    "die_delay",
    "die_length",
    "dielectric_model",
    "embedded_files",
    "generated",
    "gr_bbox",
    "gr_vector",
    "grid_origin",
    "group",
    "hatch_border_algorithm",
    "hatch_gap",
    "hatch_min_hole_area",
    "hatch_orientation",
    "hatch_smoothing_level",
    "hatch_smoothing_value",
    "hatch_thickness",
    "image",
    "island_area_min",
    "island_removal_mode",
    "mode",
    "placement",
    "point",
    "property",
    "radius",
    "smoothing",
    "spec_frequency",
    "teardrops",
    "thermal_bridge_angle",
    "thermal_bridge_width",
    "thermal_gap",
    "thermal_width",
    "units",
    "zone_connect",
    "zone_defaults",
    "stackup",
];

/// Words of KiCad's files that a maker or an assembler has to do with, and what they stand for.
const KNOWN: [(&str, &str); 3] = [
    ("barcode", "barcodes"),
    ("variant", "part variants (the files use the main one)"),
    ("variants", "design variants (the files use the main one)"),
];

/// What will not be in the files of a design, or not as it was meant. Empty when all of it will be.
pub(super) fn of(design: &Design) -> Vec<String> {
    let Some(file) = &design.file else { return vec![] };
    let mut out = vec![];
    if file.refuses().is_some() {
        out.push("features from a newer version of KiCad".to_owned());
    }
    match file.repairs {
        0 => {}
        1 => out.push("damaged content in one place in the board file".to_owned()),
        places => out.push(format!("damaged content in {places} places in the board file")),
    }
    out.extend(file.notes().iter().filter_map(in_words));
    out
}

/// `None` when it makes no difference to the files.
fn in_words(note: &Note) -> Option<String> {
    let what = note.what.as_str();
    let words = match note.kind {
        NoteKind::Problem => what.to_owned(),
        NoteKind::Approximate => format!("the exact look of {what}"),
        NoteKind::LeftOut if HARMLESS.contains(&what) => return None,
        NoteKind::LeftOut | NoteKind::Unknown => {
            let known = KNOWN.iter().find(|(word, _)| *word == what);
            known.map_or_else(
                || format!("“{what}” (not recognised)"),
                |(_, words)| (*words).to_owned(),
            )
        }
    };
    let places = match note.count {
        0 | 1 => String::new(),
        count => format!(", in {count} places"),
    };
    let line = match note.line {
        0 => String::new(),
        line => format!(" (line {line} of the board file)"),
    };
    Some(words + &places + &line)
}
