//! What to know before files are made, and the way to each.

use ecad_model::Severity;
use gpui::{Context, Window};

use crate::{
    checks::{Set, State},
    editing::Then,
    panels::tables::found::Show,
    refilling::Wanted,
    workspace::Workspace,
};

/// Something about the board that the files will have as well, or lack.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Warning {
    pub severity: Severity,
    pub words: String,
    /// What its button says and does.
    pub lead: Option<(&'static str, Lead)>,
}

/// Where the button of a warning leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lead {
    Errors,
    Missed,
    Check,
    ToRoute,
    Save,
    Refill,
    Unread,
    Parts,
}

impl Workspace {
    /// The gravest first. None of it keeps anyone from making files.
    pub(super) fn export_warnings(&self) -> Vec<Warning> {
        let mut out = vec![];
        let mut warn = |severity, words: String, lead| out.push(Warning { severity, words, lead });
        let errors = self.checks.of(Set::Board).findings.as_ref().map_or(0, |f| f.errors);
        if errors > 0 {
            let then = if self.settings.export.check_first {
                "Nothing will be made until they are put right."
            } else {
                "Files made now will include them."
            };
            let words = format!("{}. {then}", counted(errors, "error"));
            warn(Severity::Error, words, Some(("See checks", Lead::Errors)));
        }
        match self.connections.as_ref().map(|c| c.missing) {
            Some(0) => {}
            Some(missing) => {
                let words = format!("{} to route.", counted(missing, "connection"));
                warn(Severity::Error, words, Some(("See nets", Lead::ToRoute)));
            }
            None => warn(
                Severity::Warning,
                "What is left to route is not known yet.".to_owned(),
                None,
            ),
        }
        if let Some((words, name, lead)) = self.unchecked() {
            warn(Severity::Warning, words, Some((name, lead)));
        }
        if let Some(words) = self.unfilled() {
            let can = !self.will_refill() && self.is_available("refill");
            let lead = can.then_some(("Refill", Lead::Refill));
            warn(Severity::Warning, words, lead);
        }
        if self.editing.is_unsaved() {
            let words = "The last changes are not saved, but will be in the files.".to_owned();
            let lead = self.is_available("save").then_some(("Save", Lead::Save));
            warn(Severity::Warning, words, lead);
        }
        let in_doubt = self.bom.in_doubt;
        if in_doubt > 0 && self.settings.export.parts {
            let words = format!("{} of the bill of materials to check.", counted(in_doubt, "line"));
            warn(Severity::Warning, words, Some(("See lines", Lead::Parts)));
        }
        let unread = self.export.unread.len();
        if unread > 0 {
            let words = format!("{} will be missing or not exact.", counted(unread, "thing"));
            let name = if self.export.lists_unread { "Hide" } else { "See what" };
            warn(Severity::Warning, words, Some((name, Lead::Unread)));
        }
        out
    }

    /// What is not known of the board, as the checks did not get to it, and what to do about it.
    fn unchecked(&self) -> Option<(String, &'static str, Lead)> {
        let is_old = self.is_out_of_date(Set::Board);
        let (words, name, lead) = match &self.checks.of(Set::Board).state {
            State::Never => ("The board has not been checked.".to_owned(), "Check", Lead::Check),
            State::Running(_) => (
                "The checks of the board are not done yet.".to_owned(),
                "See checks",
                Lead::Missed,
            ),
            State::Stopped => (
                "The checks were stopped before their end.".to_owned(),
                "Check",
                Lead::Check,
            ),
            State::Failed(why) => (format!("The board was not checked. {why}"), "See checks", Lead::Missed),
            State::Done if is_old => (
                "The board has changed since it was checked.".to_owned(),
                "Check",
                Lead::Check,
            ),
            State::Done if !self.not_checked(Set::Board).is_empty() => {
                ("Not everything was checked.".to_owned(), "See what", Lead::Missed)
            }
            State::Done => return None,
        };
        Some((words, name, lead))
    }

    /// What is wrong with the copper areas, if they are empty or older than what is around them.
    fn unfilled(&self) -> Option<String> {
        if self.will_refill() {
            return Some(
                "The copper areas are being filled. Files made before that is done have their old copper.".into(),
            );
        }
        let areas = self.design.board.zones.iter().filter(|zone| zone.keepout.is_none());
        let empty = areas.filter(|zone| zone.fills.is_empty()).count();
        if empty > 0 {
            let words = match empty {
                1 => "One copper area is not filled".to_owned(),
                _ => format!("{empty} copper areas are not filled"),
            };
            return Some(words + ", and will be missing.");
        }
        self.areas_are_old()
            .then(|| "Copper areas were not filled again since the board has changed.".to_owned())
    }

    pub(super) fn follow_lead(&mut self, lead: Lead, window: &mut Window, cx: &mut Context<Self>) {
        match lead {
            Lead::Check => self.run_checks(Set::Board, cx),
            Lead::Save => self.save(Then::Nothing, window, cx),
            Lead::Refill => self.refill(Wanted::All, cx),
            Lead::Unread => self.export.lists_unread = !self.export.lists_unread,
            // These close the window first, as what they show is under it.
            Lead::ToRoute => self.run("toroute", window, cx),
            Lead::Parts => self.run("bomcheck", window, cx),
            Lead::Errors => {
                self.close_overlay(window, cx);
                self.list_findings(Set::Board, Show::Errors, window, cx);
            }
            Lead::Missed => {
                self.close_overlay(window, cx);
                self.list_missed(Set::Board, window, cx);
            }
        }
        cx.notify();
    }
}

pub(super) fn counted(count: usize, name: &str) -> String {
    match count {
        1 => format!("1 {name}"),
        _ => format!("{count} {name}s"),
    }
}
