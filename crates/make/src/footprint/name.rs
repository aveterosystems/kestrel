//! What KiCad's library convention calls a footprint, such as `QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm`: KLC F2.1, F2.2 and
//! F3.1 to F3.4. A 3D body can be made from it, as it holds the sizes.

use super::{Package, Style, pads::Pad};

pub(super) fn of(package: &Package, body: [f64; 2], pads: &[Pad]) -> String {
    let exposed = package.exposed.as_ref();
    let count = pads
        .iter()
        .filter(|pad| !pad.number.is_empty() && !pad.is_heatsink)
        .count();
    let [x, y] = body.map(short);
    let pitch = package.pitch().map(short).unwrap_or_default();
    let grid = format!("{}x{}", package.columns, package.rows);
    match package.style {
        Style::Chip | Style::Folded | Style::Melf => {
            let kind = match package.style {
                Style::Chip => "Chip",
                Style::Folded => "Moulded",
                _ => "MELF",
            };
            return format!("{kind}_{x}x{y}mm");
        }
        Style::Holes if package.around => {
            return format!("DIP-{count}_W{}mm", package.column_pitch().map(two).unwrap_or_default());
        }
        Style::Holes => {
            let pitch = package.pitch().map(two).unwrap_or_default();
            // KiCad has two digits for the rows of pins.
            return format!("PinHeader_{}x{:02}_P{pitch}mm_Vertical", package.columns, package.rows);
        }
        Style::Balls => return format!("BGA-{count}_{x}x{y}mm_Layout{grid}_P{pitch}mm"),
        Style::Lands => return format!("LGA-{count}_{x}x{y}mm_Layout{grid}_P{pitch}mm"),
        _ => {}
    }
    let is_quad = package.sides.iter().filter(|count| **count > 0).count() > 2;
    let family = match (package.style, is_quad) {
        (Style::GullWing, true) => "QFP",
        (Style::GullWing, _) if count <= 6 && body[1] < 3.2 => "SOT",
        (Style::GullWing, _) if package.pitch().is_ok_and(|pitch| pitch > 0.8) => "SOIC",
        (Style::GullWing, _) => "TSSOP",
        (Style::FlatLead, _) => "SOT",
        (Style::NoLead, true) => "QFN",
        (Style::NoLead, _) => "DFN",
        _ => "Package",
    };
    let mut name = format!("{family}-{count}");
    if exposed.is_some() {
        name += "-1EP";
    }
    name += &format!("_{x}x{y}mm");
    if !pitch.is_empty() {
        name += &format!("_P{pitch}mm");
    }
    if let Some(exposed) = exposed {
        let [x, y] = exposed.size.map(|size| short(size.usual_mm()));
        name += &format!("_EP{x}x{y}mm");
        if exposed.vias.iter().all(|count| *count > 0) {
            name += "_ThermalVias";
        }
    }
    name
}

/// Whether the 3D view can draw a body by this name.
pub(super) fn has_body(style: Style, name: &str) -> bool {
    match style {
        Style::Melf | Style::Lands | Style::Drawn => false,
        Style::Holes => name.starts_with("PinHeader"),
        _ => true,
    }
}

/// Without zeros at the end.
fn short(length: f64) -> String {
    ((length * 100.).round() / 100.).to_string()
}

fn two(length: f64) -> String {
    format!("{length:.2}")
}
