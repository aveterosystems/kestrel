//! A footprint made from the sizes of a package.
//!
//! There are two ways in. A land pattern that the datasheet draws is taken as it is. Without one, the pads are worked
//! out from the sizes of body and leads with their tolerances, by IPC-7351B. What is drawn round them follows KiCad's
//! library convention (KLC), so that a made footprint looks like one of KiCad's.
//!
//! - `package`: what is known of the package
//! - `size`: a size with its tolerance, as datasheets write it
//! - `goals`: the solder fillets that IPC asks for, by kind of lead
//! - `lands`: a pad from a lead and those fillets
//! - `pads`: the pads of each kind of package: `ends` for two, `sides` for rows along the edges, `grid` for balls and
//!   lands under the body, `holes` for pins through the board, `drawn` for those of a land pattern
//! - `exposed`: the pad under the body, with its paste and thermal vias
//! - `drawing`: courtyard, fabrication outline, silkscreen and texts
//! - `marks`: what tells pin 1 on the silkscreen
//! - `name`: what KiCad would call it
//! - `table`: the pads of a land pattern from a table

mod drawing;
mod exposed;
mod goals;
mod lands;
mod marks;
mod name;
mod package;
mod pads;
mod size;
mod table;
#[cfg(test)]
mod tests;

use ecad_kicad::{new_footprint, parse_footprint, write_footprint};
use ecad_model::{FootprintFlags, LayerId, LibraryFootprint, Nm, PadKind, mm};
use ecad_parts::plain_layers;

pub use goals::Density;
pub use package::{DrawnPad, DrawnShape, Exposed, Land, Package, Style};
pub use size::Size;
pub use table::pads_from_table;

/// The least that the board can be made with, which a made footprint keeps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub clearance: Nm,
    pub hole: Nm,
    /// The copper round a hole.
    pub ring: Nm,
}

impl Default for Limits {
    /// Those of a new board in KiCad.
    fn default() -> Self {
        Self {
            clearance: 200_000,
            hole: 300_000,
            ring: 100_000,
        }
    }
}

impl Limits {
    /// Those of a board, and the usual ones where it doesn't say.
    pub fn of(board: &ecad_model::Limits) -> Self {
        let usual = Self::default();
        Self {
            clearance: board.clearance.unwrap_or(usual.clearance),
            hole: board.hole.unwrap_or(usual.hole),
            ring: board.annular_ring.unwrap_or(usual.ring),
        }
    }
}

/// A connector for a plug from the side reaches the edge of the board or goes over it, but for a chamfer, in millimetres.
const SHORT_OF_EDGE: f64 = 1.;

/// A footprint that was made.
#[derive(Clone, Debug)]
pub struct Made {
    pub name: String,
    /// Its file, as KiCad would write it.
    pub text: String,
    /// The same, read for [`plain_layers`].
    pub read: LibraryFootprint,
    /// How the pads were worked out, and what had to give way, one line for each.
    pub notes: Vec<String>,
}

/// Makes the footprint of a package. An error says what is missing, or what can't be right.
pub fn make(package: &Package, limits: &Limits) -> Result<Made, String> {
    let mut notes = vec![];
    let mut pads = pads::of(package, limits, &mut notes)?;
    let body = package.body_size(&pads)?;
    let origin = pads::origin(package, &pads);
    let edge = package.board_edge()?;
    let short = edge.map_or(0., |(axis, at)| at.abs() - body[axis] / 2.);
    if short > SHORT_OF_EDGE {
        notes.push(format!(
            "The body ends {short:.2} mm before the edge of the board. Pads and edge count from the middle of the body."
        ));
    }
    let drawing = drawing::Drawing::new(package, body, &pads, origin, edge);
    if let Some(exposed) = &package.exposed {
        pads.extend(exposed::pads(exposed, package, limits, &pads, &mut notes)?);
    }
    let usual_name = name::of(package, body, &pads);
    let name = match package.name.trim() {
        "" => usual_name.clone(),
        name => name.to_owned(),
    };
    if name.contains(['/', '\\', ':', '"']) {
        return Err("A footprint name can't contain / \\ : or \".".into());
    }

    let layers = plain_layers();
    let failed = |why: ecad_kicad::Error| format!("Couldn't write the footprint: {why}");
    let empty = new_footprint(&name);
    let mut footprint = parse_footprint(empty.clone().into_bytes(), name.as_ref(), &layers)
        .map_err(failed)?
        .footprint;
    footprint.pads = pads.iter().map(|pad| pad.on(&layers)).collect();
    footprint.description = Some(package.words(&name).into());
    let through = package.style == Style::Holes || pads.iter().any(|pad| pad.kind == PadKind::Through && !pad.is_via);
    footprint.flags = FootprintFlags {
        smd: !through,
        through_hole: through,
        ..footprint.flags
    };
    drawing.put_into(&mut footprint, &layers);
    move_origin(
        &mut footprint,
        ecad_model::Point::new(exact(origin[0]), exact(origin[1])),
    );
    let text = write_footprint(&empty, &layers, &footprint).map_err(failed)?;
    let text = with_tags(&text, package);
    let text = match name::has_body(package.style, &usual_name) {
        true => with_model(&text, &usual_name),
        false => text,
    };
    let read = parse_footprint(text.clone().into_bytes(), name.as_ref(), &layers).map_err(failed)?;
    // Both ways across a square package ask for the same.
    notes.dedup();
    Ok(Made {
        name,
        text,
        read,
        notes,
    })
}

/// Words to find it by, which KLC F9.1 asks for and the model has no place for.
fn with_tags(text: &str, package: &Package) -> String {
    let tags = format!("(tags {})", ecad_kicad::quote(package.style.tags()));
    text.replacen("\n\t(property ", &format!("\n\t{tags}\n\t(property "), 1)
}

/// The file of a 3D body, which KLC F9.3 wants named even where there is none yet. Its name holds the sizes, by which
/// the 3D view draws a body of its own.
fn with_model(text: &str, name: &str) -> String {
    let path = ecad_kicad::quote(&format!("{name}.step"));
    let place = "\t\t(offset\n\t\t\t(xyz 0 0 0)\n\t\t)\n\t\t(scale\n\t\t\t(xyz 1 1 1)\n\t\t)\n\t\t(rotate\n\t\t\t(xyz 0 0 0)\n\t\t)\n";
    let end = text.trim_end().strip_suffix(')').unwrap_or(text);
    format!("{end}\t(model {path}\n{place}\t)\n)\n")
}

fn move_origin(footprint: &mut ecad_model::Footprint, to: ecad_model::Point) {
    let by = ecad_model::Point::ZERO - to;
    footprint.pads.iter_mut().for_each(|pad| pad.at = pad.at + by);
    footprint
        .shapes
        .iter_mut()
        .for_each(|shape| shape.kind.each_point(|p| *p = *p + by));
    footprint.texts.iter_mut().for_each(|text| text.at = text.at + by);
    let named = footprint.properties.iter_mut().filter_map(|p| p.text.as_mut());
    named.for_each(|text| text.at = text.at + by);
}

/// A layer by its name, in the layers that a footprint is made for.
fn layer(layers: &[ecad_model::Layer], name: &str) -> LayerId {
    LayerId(layers.iter().position(|layer| &*layer.name == name).unwrap_or(0) as u8)
}

/// A place or a length, to a tenth of a micrometre, as KiCad's libraries go no finer.
fn exact(length: f64) -> Nm {
    mm((length * 1e4).round() / 1e4)
}
