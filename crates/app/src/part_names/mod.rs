//! Which parts show their name on the board. It is about the screen alone: the silkscreen stays as it is.
//!
//! Test points and mounting holes start without one, as there are many of them and they are small. What the user turns
//! on or off is kept with the project, for each part by its uuid.
//!
//! - `groups`: the parts by sheet, by block of a sheet or by kind
//! - `section`: the part of the properties panel where they are turned on and off

mod groups;
mod section;
#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use ecad_model::Footprint;
use ecad_parts::Family;
use gpui::Context;

use crate::workspace::Workspace;
use groups::{NameGroup, NamesBy, groups};

/// The parts whose names the user turned on or off, by their uuids.
pub(crate) type Turned = BTreeMap<String, bool>;

#[derive(Default)]
pub(crate) struct PartNames {
    turned: Turned,
    /// The parts without a name, as the drawing takes them.
    unnamed: Arc<BTreeSet<Arc<str>>>,
    by: NamesBy,
    groups: Vec<NameGroup>,
    /// The name of the group whose parts are listed.
    open: Option<String>,
}

impl PartNames {
    pub(crate) fn unnamed(&self) -> Arc<BTreeSet<Arc<str>>> {
        self.unnamed.clone()
    }

    fn shows(&self, part: &Footprint) -> bool {
        shows(&self.turned, part)
    }
}

fn shows(turned: &Turned, part: &Footprint) -> bool {
    turned.get(&*part.uuid).copied().unwrap_or_else(|| shows_at_first(part))
}

fn shows_at_first(part: &Footprint) -> bool {
    !matches!(Family::of(part.reference()), Family::TestPoints | Family::Holes)
}

/// Whether all of some answers are yes, or none, or `None` for some of them.
fn all_or_none(mut answers: impl Iterator<Item = bool>) -> Option<bool> {
    let first = answers.next()?;
    answers.all(|answer| answer == first).then_some(first)
}

impl Workspace {
    /// Goes to what was kept for the project that was opened.
    pub(crate) fn names_opened(&mut self) {
        let kept = self.file.as_deref().and_then(|file| self.settings.part_names.get(file));
        self.part_names = PartNames {
            turned: kept.cloned().unwrap_or_default(),
            by: self.part_names.by,
            ..Default::default()
        };
    }

    /// Puts the parts of the design in their groups, after a change to either.
    pub(crate) fn fill_part_names(&mut self) {
        self.part_names.groups = groups(&self.design, self.part_names.by);
        self.find_unnamed();
    }

    fn find_unnamed(&mut self) {
        let parts = self.design.board.footprints.iter();
        let unnamed = parts.filter(|part| !self.part_names.shows(part));
        self.part_names.unnamed = Arc::new(unnamed.map(|part| part.uuid.clone()).collect());
    }

    /// Whether some parts show their names. `None` if only some of them do.
    pub(crate) fn names_show(&self, parts: &[usize]) -> Option<bool> {
        let parts = parts.iter().filter_map(|&n| self.design.board.footprints.get(n));
        all_or_none(parts.map(|part| self.part_names.shows(part)))
    }

    /// Turns the names of some parts on, or off if all of them are on.
    pub(crate) fn turn_names(&mut self, parts: &[usize], cx: &mut Context<Self>) {
        let on = self.names_show(parts) != Some(true);
        for part in parts.iter().filter_map(|&n| self.design.board.footprints.get(n)) {
            if on == shows_at_first(part) {
                self.part_names.turned.remove(&*part.uuid);
            } else {
                self.part_names.turned.insert(part.uuid.to_string(), on);
            }
        }
        // A name that is asked for has to show.
        if on {
            self.board_shows.extras.insert("refs");
        }
        self.find_unnamed();
        self.keep_part_names(cx);
        cx.notify();
    }

    fn keep_part_names(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.file.clone() else { return };
        let settings = &mut self.settings;
        // Only those that are still listed as recent are kept.
        settings.part_names.retain(|file, _| settings.recent.contains(file));
        if self.part_names.turned.is_empty() {
            settings.part_names.remove(&file);
        } else {
            settings.part_names.insert(file, self.part_names.turned.clone());
        }
        self.save_settings_soon(cx);
    }
}
