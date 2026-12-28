//! The pads of a package, in millimetres from the middle of its body.
//!
//! - this file: a pad while the footprint is made, and which way a package goes
//! - `ends`: chips, MELF and moulded bodies with two ends
//! - `sides`: rows of leads along the edges
//! - `grid`: balls and lands under the body
//! - `holes`: pins through the board
//! - `drawn`: the pads of a land pattern, one by one

mod drawn;
mod ends;
mod grid;
mod holes;
mod sides;

use ecad_edit::footprint::pad_layers;
use ecad_model::{Layer, LayerSet, PadJoin, PadJoining, PadKind, PadShape, PadUse, Point};

use super::{Density, Limits, Package, Size, Style, exact, layer};

#[cfg(test)]
pub(super) use grid::row_letters;

/// What a pad is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Stack {
    /// Copper, the opening in the mask, and paste where there is no hole.
    #[default]
    Usual,
    /// Without paste, which has pads of its own.
    NoPaste,
    Paste,
    /// Copper on every layer, and no opening in the mask.
    Via,
    /// Copper on the other side.
    Bottom,
}

/// One pad, before it goes on layers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Pad {
    pub number: String,
    pub kind: PadKind,
    pub shape: PadShape,
    pub at: [f64; 2],
    pub size: [f64; 2],
    /// How wide and high.
    pub hole: Option<[f64; 2]>,
    pub stack: Stack,
    pub is_via: bool,
    pub is_heatsink: bool,
}

impl Pad {
    /// A pad for soldering on, with corners as KiCad's libraries have them.
    pub fn flat(number: impl Into<String>, at: [f64; 2], size: [f64; 2]) -> Self {
        Self {
            number: number.into(),
            shape: rounded(size),
            at,
            size,
            ..Self::default()
        }
    }

    /// Left, top, right and bottom.
    pub fn edges(&self) -> [f64; 4] {
        let ([x, y], [w, h]) = (self.at, self.size);
        [x - w / 2., y - h / 2., x + w / 2., y + h / 2.]
    }

    pub fn on(&self, layers: &[Layer]) -> ecad_model::Pad {
        let named = |names: &[&str]| -> LayerSet { names.iter().map(|name| layer(layers, name)).collect() };
        let on = match self.stack {
            Stack::Usual => pad_layers(self.kind, layers),
            Stack::NoPaste => named(&["F.Cu", "F.Mask"]),
            Stack::Paste => named(&["F.Paste"]),
            Stack::Via => named(&["F.Cu", "B.Cu"]),
            Stack::Bottom => named(&["B.Cu"]),
        };
        ecad_model::Pad {
            number: self.number.as_str().into(),
            kind: self.kind,
            used_as: if self.is_heatsink {
                PadUse::Heatsink
            } else {
                PadUse::Plain
            },
            shape: self.shape.clone(),
            at: Point::new(exact(self.at[0]), exact(self.at[1])),
            size: (exact(self.size[0]), exact(self.size[1])),
            drill: self.hole.map(|[width, height]| (exact(width), exact(height))),
            layers: on,
            joining: PadJoining {
                // KLC F6.3: heat has to get out of it.
                join: (self.is_heatsink && self.stack != Stack::Paste).then_some(PadJoin::Solid),
                ..PadJoining::default()
            },
            ..ecad_model::Pad::default()
        }
    }
}

/// Corners of a quarter of the shorter side, and 0.25 mm at most: what KiCad's generator takes for KLC F6.3.
pub(super) fn rounded(size: [f64; 2]) -> PadShape {
    let short = size[0].min(size[1]);
    PadShape::RoundRect {
        ratio: (0.25 / short).min(0.25),
    }
}

/// The pads of a package without the exposed one, and in `notes` how they were worked out.
pub(super) fn of(package: &Package, limits: &Limits, notes: &mut Vec<String>) -> Result<Vec<Pad>, String> {
    let pads = match package.style {
        Style::Chip | Style::Melf | Style::Folded => ends::pads(package, notes),
        Style::GullWing | Style::FlatLead | Style::NoLead => sides::pads(package, limits, notes),
        Style::Balls | Style::Lands => grid::pads(package, notes),
        Style::Holes => holes::pads(package, limits, notes),
        Style::Drawn => drawn::pads(package, notes),
    }?;
    if pads.is_empty() {
        return Err("The package has no pins.".into());
    }
    match pads.iter().find(|pad| pad.size.iter().any(|side| *side < 0.05)) {
        Some(pad) => Err(format!(
            "Pad {} would be smaller than 0.05 mm. Check the sizes of the leads.",
            pad.number
        )),
        None => Ok(pads),
    }
}

/// Where the footprint is held: the middle of the body, or pad 1 for pins through the board, by KLC F6.2 and F7.2.
pub(super) fn origin(package: &Package, pads: &[Pad]) -> [f64; 2] {
    let first = pads
        .iter()
        .find(|pad| package.style == Style::Holes && pad.hole.is_some());
    first.map_or([0.; 2], |pad| pad.at)
}

/// What the courtyard keeps round body and pads, in millimetres. For what no table has it is that of KLC F5.3, with the
/// other levels as IPC-7351B has them.
pub(super) fn courtyard_of(package: &Package) -> f64 {
    let levels = match package.style {
        Style::Chip | Style::Melf | Style::Folded => {
            let length = package.body.map_or(0., |body| Size::usual_mm(body[0]));
            return ends::table(package.style, length).goals(package.density).courtyard;
        }
        Style::GullWing | Style::FlatLead | Style::NoLead => return sides::courtyard(package),
        // IPC-7352 table 3-11.
        Style::Balls => [2., 1., 0.5],
        // KLC asks for more round connectors.
        Style::Holes if !package.around => [1., 0.5, 0.25],
        Style::Lands | Style::Holes | Style::Drawn => [0.5, 0.25, 0.1],
    };
    levels[match package.density {
        Density::Most => 0,
        Density::Nominal => 1,
        Density::Least => 2,
    }]
}

/// How many rows and columns there may be, as no package has more.
fn check_count(count: u32) -> Result<u32, String> {
    match count {
        0 => Err("The number of pins is missing.".into()),
        1..=100 => Ok(count),
        _ => Err("A row can have at most 100 pins.".into()),
    }
}
