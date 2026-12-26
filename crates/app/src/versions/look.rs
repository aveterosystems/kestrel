//! What a version changed: its own files are read, checked and solved like those of the open design, away from the
//! window.

use std::{path::Path, sync::Arc};

use ecad_compare::{
    summary,
    versions::{Revision, copy_at},
};
use ecad_render::SheetStyle;
use gpui::Context;

use crate::{
    background::{in_background, on_few_cores},
    checks::count_on_board,
    compare::{From, Scratch, differences, read},
    design::{Design, open::open_with},
    simulate::{Simulation, lost},
    workspace::Workspace,
};

/// How many of the newest versions the chart needs.
pub(super) const CHARTED: usize = 8;

/// What is known of a version.
pub(super) struct Look {
    /// What it changed from the one before, in a few words. Empty when that is nothing one can see.
    pub changes: String,
    /// Errors and warnings on its board.
    pub found: Option<(usize, usize)>,
    /// The most voltage any part loses on each supply net, in volts.
    pub lost: Vec<(String, f64)>,
}

pub(super) fn lost_on(nets: &[(String, f64)], net: &str) -> Option<f64> {
    nets.iter().find(|(name, _)| name == net).map(|(_, lost)| *lost)
}

impl Workspace {
    /// Looks into the next version that is on show and not known yet: the chosen one, the one before it, and then those
    /// of the chart.
    pub(super) fn look_into_versions(&mut self, cx: &mut Context<Self>) {
        let (Some(file), Some(list)) = (self.file.clone(), self.versions.list.clone()) else {
            return;
        };
        if self.versions.looking.is_some() {
            return;
        }
        let chosen = self.chosen_version();
        let wanted = [chosen, chosen + 1].into_iter().chain(0..CHARTED);
        let is_new = |at: &usize| list.get(*at).is_some_and(|v| !self.versions.looks.contains_key(&v.id));
        let Some(at) = wanted.into_iter().find(is_new) else {
            return;
        };
        let (version, before) = (list[at].clone(), list.get(at + 1).cloned());
        let (id, design) = (version.id.clone(), self.design.clone());
        let work = move || on_few_cores(|| look(&file, &design, &version, before));
        let found = in_background(work, cx);
        let task = cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                let Some((id, _)) = this.versions.looking.take() else {
                    return;
                };
                let found = found.unwrap_or_else(|| Err("Couldn't read this version (internal error).".to_owned()));
                this.versions.looks.insert(id, found.map(Arc::new));
                cx.notify();
            });
        });
        self.versions.looking = Some((id, task));
    }

    /// Where the version looked at is in the list.
    pub(super) fn chosen_version(&self) -> usize {
        let (chosen, list) = (&self.versions.chosen, self.versions.list.as_deref());
        let at = |id: &String| list?.iter().position(|version| version.id == *id);
        chosen.as_ref().and_then(at).unwrap_or(0)
    }
}

/// `design` is the open one, which says what the files of the project are called.
fn look(file: &Path, design: &Design, version: &Revision, before: Option<Revision>) -> Result<Look, String> {
    let scratch = Scratch::new();
    let copy = copy_at(file, &version.id, &scratch.0)?;
    let then = open_with(&copy, None, SheetStyle::default())?;
    let changes = match before {
        None => "The first version".to_owned(),
        // The project may have begun with this one, although the folder is older.
        Some(before) => read(design, &From::Git(before)).map_or_else(
            |_| "Nothing to compare with before it".to_owned(),
            |earlier| summary(&differences(&then, &earlier)),
        ),
    };
    let loaded = Simulation::new(&then).loaded(&then);
    Ok(Look {
        changes,
        found: count_on_board(&then),
        lost: loaded.map(|setup| lost(&then.board, setup)).unwrap_or_default(),
    })
}

#[cfg(test)]
impl super::Versions {
    /// What is known of each version, newest first.
    pub(crate) fn in_words(&self) -> Vec<String> {
        let list = self.list.iter().flat_map(|list| list.iter());
        let looks = list.filter_map(|version| self.looks.get(&version.id));
        looks
            .map(|look| match look {
                Ok(look) => format!("{}, {} errors", look.changes, look.found.map_or(0, |found| found.0)),
                Err(why) => why.clone(),
            })
            .collect()
    }
}
