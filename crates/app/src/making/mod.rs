//! The windows that make a part no library has, from what its datasheet says: "New footprint from package" and "New
//! symbol from pins". What is typed stands at the left, and the drawing at the right follows each letter. The result opens
//! in the footprint or symbol editor, to be corrected by hand and saved like any other.
//!
//! How a part is made is up to `ecad_make`.
//!
//! - `package_form`: what is asked of a package by its kind, and the package that makes; `examples`: what stands there
//!   at first; `pins_form`: what is asked of a symbol
//! - `opening`: opening a window, making the part anew when something changes, and going on to the editor
//! - `boxes`: the boxes to type in
//! - `view`: what both windows share; `package_view` and `pins_view`: what each asks

mod boxes;
mod examples;
mod opening;
mod package_form;
mod package_view;
mod pins_form;
mod pins_view;
#[cfg(test)]
mod tests;
mod view;

use std::collections::BTreeMap;

use ecad_make::{footprint, symbol};
use gpui::{Entity, SharedString, Task};
use gpui_base::input::{InputState, TextareaState};

use crate::parts::Stage;
use boxes::Asked;
use package_form::PackageForm;
use pins_form::PinsForm;

/// What the windows make.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Making {
    #[default]
    Footprint,
    Symbol,
}

/// The state of both windows. What was typed stays for the next time.
#[derive(Default)]
pub(crate) struct Maker {
    what: Making,
    package: PackageForm,
    part: PinsForm,
    /// The boxes that have been on show, and what each says while it is empty.
    boxes: BTreeMap<Asked, (Entity<InputState>, SharedString)>,
    /// The pads of a land pattern, and the pins.
    tables: BTreeMap<Making, Entity<TextareaState>>,
    /// Made when a window first opens.
    pub(crate) stage: Option<Stage>,
    /// What was made last. It stays on show while something typed can't be used.
    made: Option<Made>,
    /// Why what is typed now can't be made.
    wrong: Option<String>,
    work: Option<Task<()>>,
}

/// A part that was made, ready to show and to open.
enum Made {
    Footprint(Box<footprint::Made>, ecad_parts::Bench),
    Symbol(Box<symbol::Made>, ecad_parts::Bench),
}

impl Made {
    fn bench(&self) -> &ecad_parts::Bench {
        match self {
            Self::Footprint(_, bench) | Self::Symbol(_, bench) => bench,
        }
    }

    /// Whether there is a 3D body to show.
    fn has_body(&self) -> bool {
        matches!(self, Self::Footprint(made, _) if !made.read.footprint.models.is_empty())
    }

    fn text(&self) -> &str {
        match self {
            Self::Footprint(made, _) => &made.text,
            Self::Symbol(made, _) => &made.text,
        }
    }

    /// How it was made, and what was guessed.
    fn notes(&self) -> &[String] {
        match self {
            Self::Footprint(made, _) => &made.notes,
            Self::Symbol(made, _) => &made.notes,
        }
    }
}
