//! What the files will lack, as it was not read of the board, in plain words.

use ecad_kicad::{Note, NoteKind};

use crate::design::Design;

/// Words of KiCad's files that make no difference to the files of a maker: what copper areas are filled again by, as
/// their copper itself is in the file, what only checks go by, and what is only for editing.
const HARMLESS: [&str; 38] = [
    "allow_missing_courtyard",
    "allow_soldermask_bridges",
    "allow_soldermask_bridges_in_footprints",
    "component_classes",
    "die_delay",
    "die_length",
    "duplicate_pad_numbers_are_jumpers",
    "embedded_files",
    "fill_segments",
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
    "island_area_min",
    "island_removal_mode",
    "jumper_pad_groups",
    "mode",
    "placement",
    "point",
    "radius",
    "smoothing",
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
const KNOWN: [(&str, &str); 17] = [
    ("backdrill", "holes that are drilled out from the back"),
    ("barcode", "barcodes"),
    ("capping", "vias to be capped"),
    ("covering", "vias to be covered"),
    ("dielectric_constraints", "that the board has controlled impedance"),
    ("edge_connector", "that the board has an edge connector"),
    ("edge_plating", "that edges of the board are plated"),
    ("filling", "vias to be filled"),
    ("image", "pictures"),
    ("padstack", "pads and vias that differ from layer to layer"),
    ("plugging", "vias to be plugged"),
    (
        "private_layers",
        "that drawings of some parts are private, so they are in the files although KiCad leaves them out",
    ),
    ("property", "what some pads are for, such as test points"),
    ("tenting", "vias and pads that the mask covers in their own way"),
    ("tertiary_drill", "holes that are drilled out twice"),
    ("variant", "variants of parts, as the files are of the main one"),
    ("variants", "variants of the design, as the files are of the main one"),
];

/// What will not be in the files of a design, or not as it was meant. Empty when all of it will be.
pub(super) fn of(design: &Design) -> Vec<String> {
    let Some(file) = &design.file else { return vec![] };
    let mut out = vec![];
    if file.refuses().is_some() {
        out.push("whatever is new in the KiCad that made the board".to_owned());
    }
    match file.repairs() {
        0 => {}
        1 => out.push("what was damaged in one place of the board's file".to_owned()),
        places => out.push(format!("what was damaged in {places} places of the board's file")),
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
                || format!("“{what}”, which is not known here"),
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
        line => format!(" (line {line} of the board's file)"),
    };
    Some(words + &places + &line)
}
