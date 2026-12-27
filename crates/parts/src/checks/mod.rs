//! Whether symbol, footprint and 3D model of a part belong together.
//!
//! - this file: what a check says, and all of them for one part
//! - [`pins`]: every pin has a pad, and every pad a pin
//! - [`legs`]: the legs of the 3D model sit on the pads
//!
//! Something is only called wrong when it is certain. What may be meant that way is a note at most.

mod legs;
mod pins;
#[cfg(test)]
mod tests;

use ecad_model::{Footprint, Model3d, SymbolDef};

pub use legs::{Legs, Triangle, legs, turned};
pub use pins::without_pin;

/// How bad it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    Good,
    Note,
    Bad,
}

/// What came of looking at one thing, in words for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub weight: Weight,
    pub text: String,
    /// By how many quarter turns the 3D model has to be turned to stand right.
    pub turn: Option<u8>,
}

impl Check {
    fn new(weight: Weight, text: impl Into<String>) -> Self {
        Self {
            weight,
            text: text.into(),
            turn: None,
        }
    }
}

/// Whether every pin has a pad and every pad a pin. `footprint` has the layers of
/// [`plain_layers`](crate::plain_layers), here as well as below.
pub fn check_pins(symbol: &SymbolDef, footprint: &Footprint) -> Vec<Check> {
    pins::check(symbol, footprint)
}

/// Whether the 3D model stands on its pads. The footprint stands at the origin, and the triangles of its models are in
/// millimetres from there, with y down and z up from the board, or say why there are none.
pub fn check_model(footprint: &Footprint, model: Result<&[Triangle], &str>) -> Option<Check> {
    if !footprint.models.iter().any(|model: &Model3d| model.visible) {
        return Some(Check::new(Weight::Note, "No 3D model for this footprint."));
    }
    let model = match model {
        Ok(model) => model,
        Err(why) => return Some(Check::new(Weight::Note, format!("The 3D model is missing: {why}"))),
    };
    let Legs { on, of } = legs(footprint, model, 0);
    if of == 0 {
        return None;
    }
    if on == of {
        return Some(Check::new(Weight::Good, "The 3D model lines up with the pads."));
    }
    // Only another way round that fits in full proves that this one is wrong.
    let turn = (1..4).find(|turn| legs(footprint, model, *turn).on == of);
    let Some(turn) = turn else {
        return Some(Check::new(
            Weight::Note,
            format!("The 3D model lines up with {on} of {of} pads."),
        ));
    };
    let off = of - on;
    let missing = if off == 1 { "pad has" } else { "pads have" };
    let text = format!("The 3D model looks rotated. {off} of {of} {missing} no lead on them.");
    Some(Check {
        turn: Some(turn),
        ..Check::new(Weight::Bad, text)
    })
}
