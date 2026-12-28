//! Drawing and editing the schematic: every change goes through here, whether from a command, a drag or a tool.
//!
//! What a change means is up to `ecad_edit::schematic`. This looks after what the window does about it, as `editing`
//! does for the board.
//!
//! - `steps`: making a change, undoing it, and taking everything else along
//! - `catch_up`: working out the nets, and all that goes by them, in the background
//! - `saved`: what follows once the schematic is in its files
//! - `chosen`: the things on the sheets that commands work on, and what to call them; `seen`: where they are seen
//! - `carry`: things that go with the pointer, from the sheet or new ones; `in_hand`: the keys that work meanwhile
//! - `carried`: what they are, and the
//!   schematic with them on it; `fresh`: new things that follow each other; `corner`: a corner of a wire by itself
//! - `words`: what fields, labels and sheets say, in the boxes of the properties panel
//! - `opened`: empty fields that were opened there to be filled in
//! - `framing`: a frame with a title and notes around parts
//! - `marks`: what parts are kept out of, such as the parts list
//! - `numbering`: giving the parts their numbers
//! - `repeat`: drawing the last thing once more
//! - `commands`: the commands that edit, when they can run and what they do

mod carried;
mod carry;
mod catch_up;
mod chosen;
mod commands;
mod corner;
mod framing;
mod fresh;
mod in_hand;
mod marks;
mod numbering;
mod opened;
mod repeat;
mod saved;
mod seen;
mod steps;
#[cfg(test)]
mod tests;
mod words;

use std::{collections::BTreeSet, path::PathBuf, sync::Arc, time::Instant};

use ecad_edit::schematic::{Clipboard, History, New};
use ecad_nets::Item;
use gpui::Task;

use crate::{design::Design, editing::typed::TypedBoxes, workspace::Selection};
use carried::Carried;
pub(crate) use carry::whole;
pub(crate) use fresh::Template;
pub(crate) use marks::{Mark, Marked};
pub(crate) use numbering::{NumberingChoices, Reach};
pub(crate) use opened::Opened;
pub(crate) use words::Word;

/// The schematic of the open design with its way back, and what is being done to it.
#[derive(Default)]
pub(crate) struct Drafting {
    /// The only place where the schematic changes. `Design::schematic` is a copy of it, which costs nothing.
    history: History,
    /// The last step made with an arrow key, when, and what was selected then. Another one soon after it joins it.
    pub(crate) nudged: Option<(u64, Instant, Selection)>,
    /// Goes up with every change, back and forth alike.
    pub revision: u64,
    /// The revision that the nets and all that goes by them were worked out for.
    known: u64,
    pub carried: Option<Carried>,
    /// What was cut or copied. It stays when another design is opened, to paste it there.
    clipboard: Option<Arc<Clipboard>>,
    /// What was drawn last, to repeat it.
    last: Option<New>,
    catching_up: Option<Task<()>>,
    /// The boxes of the properties panel.
    pub boxes: TypedBoxes<Word>,
    /// The empty fields that are open there.
    opened: Opened,
    /// How the parts were last asked to be numbered.
    pub numbering: NumberingChoices,
    /// The state that was saved last.
    pub saved: u64,
    /// The files that are not as they were read any more, as they have been saved since.
    pub written: BTreeSet<PathBuf>,
}

impl Drafting {
    pub(crate) fn new(design: &Design) -> Self {
        let file = design.schematic_file.as_ref();
        let restored = file.map(|file| file.restored.clone()).unwrap_or_default();
        Self {
            history: History::new((*design.schematic).clone()),
            // What was restored is in no file yet, however many steps are undone.
            saved: if restored.is_empty() { 0 } else { u64::MAX },
            written: restored,
            ..Self::default()
        }
    }

    /// Starts over with another schematic. Numbers go on, so that nothing mistakes it for the last one.
    pub(crate) fn open(&mut self, design: &Design) {
        *self = Self {
            revision: self.revision + 1,
            known: self.revision + 1,
            clipboard: self.clipboard.take(),
            boxes: std::mem::take(&mut self.boxes),
            ..Self::new(design)
        };
    }

    /// What goes with the pointer, by the numbers of the sheet that shows it there.
    pub(crate) fn items_in_hand(&self) -> Option<Vec<Item>> {
        let carried = self.carried.as_ref()?;
        Some(carried.landed().into_iter().map(|i| i.item).collect())
    }

    pub(crate) fn history(&self) -> &History {
        &self.history
    }

    /// Whether the nets, the lists and the findings still have to catch up with the schematic.
    pub(crate) fn is_behind(&self) -> bool {
        self.revision != self.known
    }

    /// Whether there are changes that are not in the files.
    pub(crate) fn is_unsaved(&self) -> bool {
        self.history.version() != self.saved
    }
}
