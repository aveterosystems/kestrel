//! The opening screen, which fills the window while no project is open: the project opened last in 3D with how it
//! stands, and the others opened lately.
//!
//! - `glance`: what is kept of a project for this, from when it was last open
//! - `portrait`: taking and keeping pictures of boards
//! - `listing`: reading how the projects opened lately are now
//! - `hero`: the board of the last one, which turns with the pointer
//! - `example`: the project that comes with the program, while there is no other
//! - `view`: the page; `figures`: the rows beside the large board; `tiles`: the projects below it

mod example;
mod figures;
mod glance;
mod hero;
mod listing;
pub(crate) mod portrait;
#[cfg(test)]
mod tests;
mod tiles;
mod view;

use std::path::PathBuf;

use gpui::Task;

pub(crate) use glance::Glance;

use crate::{
    start::{hero::Hero, listing::Listed},
    workspace::Workspace,
};

/// What the opening screen shows and has under way.
#[derive(Default)]
pub(crate) struct Start {
    /// The projects as they were listed, the last one first.
    listed: Vec<Listed>,
    hero: Option<Hero>,
    listing: Option<Task<()>>,
    /// Loading the large board, and then taking the pictures that are missing.
    loading: Option<Task<()>>,
    /// Taking a picture of the board that is open.
    taking: Option<Task<()>>,
    /// Where the picture of the example goes over to its heat, as a share of its width.
    split: Option<f32>,
}

impl Workspace {
    /// Whether the window has no project, not even an example.
    pub(crate) fn has_nothing_open(&self) -> bool {
        self.file.is_none() && !self.design.has_board && self.design.sheets.is_empty()
    }

    /// Whether the opening screen is there in place of the drawings and all around them.
    pub(crate) fn shows_start(&self) -> bool {
        self.has_nothing_open() && !self.in_library_editor()
    }

    /// Opens a project and goes to a place in it by a command.
    fn open_at(
        &mut self,
        path: PathBuf,
        command: Option<&'static str>,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) {
        self.run_when_open = command.into_iter().collect();
        self.open_file(path, window, cx);
    }
}
