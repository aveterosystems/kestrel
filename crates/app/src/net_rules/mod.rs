//! What single nets ask for themselves, in their properties: widths, vias, clearance, layers, length, how pads join
//! copper areas, and what the router goes by. What a net leaves open is shown in grey, with who decides it.
//!
//! - `figures`: the figures a net can have, and the rows they stand in; `shown`: what one net or several ask for and
//!   what counts for them
//! - `change`: giving nets other settings, as one step, and the rules that this goes by
//! - `boxes`: the rows of boxes for figures, and what is typed there; `rows`: what the rows have alike
//! - `sections`: the parts of the panel
//! - `layers`, `joining`, `routing`: the rows that are no figures
//! - `ratsnest`: whether what is still to route is drawn
//! - `gone`: settings of nets that the board does not have any more

mod boxes;
mod change;
mod figures;
mod gone;
mod joining;
mod layers;
mod ratsnest;
mod routing;
mod rows;
mod sections;
mod shown;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use ecad_model::NetId;
use ecad_rules::Rules;

use crate::editing::typed::TypedBoxes;
use figures::NetFigure;
pub(crate) use rows::in_sentence;
use shown::Shown;

/// The boxes, and what was worked out for the last picture.
#[derive(Default)]
pub(crate) struct NetRulesPanel {
    /// Each is about a state of the board and the nets with these names.
    pub boxes: TypedBoxes<NetFigure, (u64, Vec<Arc<str>>)>,
    ready: Option<Ready>,
    shown: Option<(Arc<Rules>, Vec<NetId>, Arc<Shown>)>,
}

/// The rules of the board as it is now.
struct Ready {
    revision: u64,
    rules: Arc<Rules>,
    /// The nets with settings that the board does not have.
    gone: Vec<Arc<str>>,
}

impl NetRulesPanel {
    /// The nets have changed without a change of the board, so what is ready no longer holds.
    pub(crate) fn forget_rules(&mut self) {
        self.ready = None;
    }
}
