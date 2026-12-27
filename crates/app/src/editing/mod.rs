//! Editing the board: every change goes through here, whether from a command, a drag or a typed figure.
//!
//! What a change means is up to `ecad_edit`. This looks after what the window does about it.
//!
//! - `steps`: making a change, undoing it, and taking everything else along
//! - `relayer`: going over to the board with other copper layers, and back
//! - `catch_up`: drawing the changed board at once, and working the rest out again in the background
//! - `carry`: things that go with the pointer, from the drawing or off the clipboard; `carried`: what they are, and
//!   the board with them on it; `places`: the grid they keep to
//! - `placing`: parts selected on the schematic or the board, placed one after the other or gathered
//! - `groups`: selecting a group as one, and going inside
//! - `commands`: the commands that edit, when they can run and what they do
//! - `documents`: the schematic and the board as what is saved; `saving`: writing them to their files; `areas`: not with
//!   old copper; `leaving`: asking before changes are lost; `recovery`: a copy for when the program stops before that;
//!   `copying`: the whole project under another name
//! - `amount`: reading lengths and angles with units and sums; `boxes`: the boxes they are typed in; `typed`: how any
//!   box shows what the design says, and keeps what is typed; `choice_figures`: boxes for what a tool makes next;
//!   `entered`: undo straight after Enter in one; `figure_rows`: the same boxes as rows of the panel;
//!   `moving_to`: where a place that is being typed leads
//! - `arrays`: pasting what was copied as a grid or round a circle; `names`: placing the names of parts;
//!   `repeating`: laying parts out as the selected ones are, or as a block is

pub(crate) mod amount;
mod areas;
mod arrays;
pub(crate) mod boxes;
mod carried;
mod carry;
mod catch_up;
mod choice_figures;
mod commands;
mod copying;
mod documents;
mod entered;
mod figure_rows;
mod groups;
mod leaving;
mod moving_to;
mod names;
pub(crate) mod places;
mod placing;
pub(crate) mod recovery;
pub(crate) mod relayer;
mod repeating;
mod saving;
mod steps;
#[cfg(test)]
mod tests;
pub(crate) mod typed;

use std::{collections::VecDeque, sync::Arc, time::Instant};

use ecad_edit::{Change, Clipboard, History};
use ecad_model::{Board, NetClass, Point};
use ecad_route::Brought;
use gpui::{Task, UniformListScrollHandle};

use crate::{
    design::{Design, board_file::Stamp},
    routing::follow::taken_away,
};
use boxes::Boxes;
use carried::Carried;
pub(crate) use commands::arrow;
pub(crate) use entered::Entered;
use groups::Grouped;
pub(crate) use leaving::{Question, Then};
use recovery::Recovery;
pub(crate) use recovery::{RecoveryCopy, ago};
pub(crate) use repeating::in_words;

/// The board of the open design with its way back, and what is being done to it.
pub(crate) struct Editing {
    /// The only place where the board changes. `Design::board` is a copy of it, which costs nothing.
    history: History,
    /// The files that its states belong to, by [`History::file`].
    files: Vec<relayer::Layered>,
    /// The board with other copper layers is being worked out.
    relayering: Option<Task<()>>,
    /// Where the list of its steps is scrolled to.
    pub steps_scroll: UniformListScrollHandle,
    /// The last step made with an arrow key, and when. Another one soon after it joins it.
    nudged: Option<(u64, Instant)>,
    /// What has changed since the scene and the facts of the design were worked out.
    since: Vec<Change>,
    /// Goes up with every change, back and forth alike.
    pub revision: u64,
    /// Goes up with every change, and whenever what is carried is another thing or turned.
    pub version: u64,
    pub carried: Option<Carried>,
    /// What follows the pointer after what does now.
    to_place: VecDeque<placing::ToPlace>,
    grouped: Grouped,
    /// How far the connections being pulled along were last from where they were worked out.
    pub pulled: Point,
    /// What was cut or copied. It stays when another design is opened, to paste it there.
    clipboard: Option<Arc<Clipboard>>,
    patching: Option<Task<()>>,
    /// Something changed while a patch was being made, so another has to follow.
    patch_again: bool,
    catching_up: Option<Task<()>>,
    /// The state that was saved last, and what the file was known by then.
    saved: u64,
    pub known: Option<Stamp>,
    /// The user knows that the file was damaged, and wants it saved as it was put right.
    repairs_known: bool,
    /// The state that the user wants saved though its areas are out of date.
    old_areas_known: Option<u64>,
    saving: Option<Task<()>>,
    asking: Option<Task<()>>,
    pub recovery: Recovery,
    /// Goes up when the facts of the design have caught up.
    pub caught_up: u64,
    boxes: Boxes,
    /// How the next array is laid out.
    pub array: arrays::ArrayChoices,
    /// The layout that is to be repeated.
    repeating: Option<repeating::Repeating>,
    /// The box for what texts on the board say.
    pub words: typed::TypedBoxes<&'static str>,
}

impl Editing {
    pub(crate) fn new(design: &Design) -> Self {
        let is_restored = design.file.as_ref().is_some_and(|f| f.is_restored);
        let mut history = History::new(design.board.clone());
        if design.file.as_ref().is_some_and(|f| f.has_old_areas) {
            // The program stopped before the areas had followed the last edit.
            history.forget_copper();
        }
        Self {
            history,
            files: relayer::Layered::first(design),
            relayering: None,
            steps_scroll: UniformListScrollHandle::new(),
            nudged: None,
            since: vec![],
            revision: 0,
            version: 0,
            carried: None,
            to_place: VecDeque::new(),
            grouped: Grouped::default(),
            pulled: Point::ZERO,
            clipboard: None,
            patching: None,
            patch_again: false,
            catching_up: None,
            // What was restored is in no file yet, however many steps are undone.
            saved: if is_restored { u64::MAX } else { 0 },
            known: design.file.as_ref().map(|f| f.stamp),
            repairs_known: false,
            old_areas_known: None,
            saving: None,
            asking: None,
            recovery: Recovery::default(),
            caught_up: 0,
            boxes: Boxes::default(),
            array: arrays::ArrayChoices::default(),
            repeating: None,
            words: typed::TypedBoxes::default(),
        }
    }

    /// Starts over with another design. Numbers go on, so that nothing mistakes its board for the last one.
    pub(crate) fn open(&mut self, design: &Design) {
        // Whoever had changes was asked about them before it came to this.
        self.recovery.forget();
        *self = Self {
            revision: self.revision + 1,
            version: self.version + 1,
            caught_up: self.caught_up + 1,
            clipboard: self.clipboard.take(),
            array: self.array,
            recovery: Recovery::new(self.recovery.root.take()),
            ..Self::new(design)
        };
    }

    /// Adds nets that are only on the schematic so far, which is no change of the board.
    fn add_nets(&mut self, nets: Vec<(Arc<str>, NetClass)>) {
        self.history.add_nets(nets);
    }

    /// Goes over to another board that stands for a schematic without one. Nothing has been done to it.
    fn replace_board(&mut self, board: Board) {
        self.replace_history(History::new(board));
    }

    /// Goes over to another board with the steps that led to it.
    pub(crate) fn replace_history(&mut self, history: History) {
        self.history = history;
        self.since.clear();
        self.revision += 1;
        self.version += 1;
    }

    pub(crate) fn history(&self) -> &History {
        &self.history
    }

    /// Takes over the tracks for where the parts are that are carried. True when others go than before.
    pub(crate) fn bring(&mut self, brought: Brought) -> bool {
        let Some(carried) = &mut self.carried else { return false };
        let is_other = brought.replaced != carried.brought.replaced;
        if is_other {
            let gone = &brought.replaced;
            let without = (!gone.is_empty()).then(|| taken_away(gone).on(self.history.board()).ok());
            carried.hidden = without.flatten().map(|without| without.change);
        }
        carried.brought = brought;
        is_other
    }

    /// Whether the drawing and the figures still have to catch up with the board.
    pub(crate) fn is_behind(&self) -> bool {
        !self.since.is_empty()
    }

    /// The state that was saved last, as the history counts them.
    pub(crate) fn saved(&self) -> u64 {
        self.saved
    }

    /// Whether the board has changes that are not in its file.
    pub(crate) fn is_unsaved(&self) -> bool {
        self.history.version() != self.saved
    }
}
