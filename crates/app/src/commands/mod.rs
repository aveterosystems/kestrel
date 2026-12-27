//! The one list of commands. Menus, the toolbar, the palette, right-click menus and shortcuts all read it.
//!
//! - `list`: every command, with its title and keys
//! - `groups`: the commands that belong together on the toolbar and in right-click menus
//! - `menus`: what each menu holds
//! - `run`: whether a command can be used now, and what it does
//! - `system_menus`: the menu bar the system draws

pub(crate) mod groups;
mod list;
pub(crate) mod menus;
mod run;
mod system_menus;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use gpui::Action;

pub(crate) use list::COMMANDS;

/// Runs a command by name. Menus and shortcuts both send this.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = app, no_json)]
pub(crate) struct Run {
    pub id: &'static str,
}

/// Opens a file from the list of recent ones in the system's menu bar.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = app, no_json)]
pub(crate) struct OpenRecent {
    pub path: PathBuf,
}

/// Where a command applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Anywhere,
    Board,
    Schematic,
    ThreeD,
    /// Only while a tool that lays copper is in hand. Its keys then count before all others.
    Routing,
    /// Only while bends are on their way, and there it comes before all others with the same keys.
    Tuning,
    /// Only while a board is built by hand, and there it comes before all others with the same keys.
    Assembly,
    /// Only in the footprint editor.
    Footprint,
    /// Only in the symbol editor.
    Symbol,
}

/// Something the user can ask for.
pub(crate) struct Command {
    pub id: &'static str,
    pub title: &'static str,
    /// Altium Designer's keys. `P T` means P, then T; `|` splits alternatives.
    pub keys: &'static str,
    pub place: Place,
    /// False until the part of the app that does it exists. Such commands show in grey.
    pub ready: bool,
    /// Left out of the palette, as other rows there do the same.
    pub hide: bool,
    /// Other words the palette finds it by.
    pub also: &'static str,
}

impl Command {
    /// Two commands can be asked for in the same place, so they cannot share keys.
    pub(crate) fn meets(&self, other: &Self) -> bool {
        // These come before all others while they count, so they may have the same keys as those.
        let is_first = |place| matches!(place, Place::Routing | Place::Tuning | Place::Assembly);
        if is_first(self.place) || is_first(other.place) {
            return self.place == other.place;
        }
        self.place == Place::Anywhere || other.place == Place::Anywhere || self.place == other.place
    }
}

pub(crate) fn index(id: &str) -> Option<usize> {
    COMMANDS.iter().position(|c| c.id == id)
}
