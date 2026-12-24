//! How the checks stand, as the tables and the status bar say it. A design counts as free of errors only when
//! everything was checked.

use gpui::Hsla;

use super::{Set, State};
use crate::workspace::Workspace;

impl Workspace {
    /// How a set stands if there is more to say than what it found.
    pub(crate) fn checks_state(&self, set: Set) -> Option<String> {
        let checking = self.checks.of(set);
        let (subject, has_older) = (set.subject(), checking.findings.is_some());
        let is_old = self.is_out_of_date(set);
        let state = match &checking.state {
            _ if !self.can_check(set) => format!("There is no {subject} to check."),
            _ if set == Set::Board && self.will_refill() => "Waiting until the copper areas are filled.".to_owned(),
            State::Never => "No checks have been run.".to_owned(),
            State::Running(running) => match running.percent {
                0 => "Checking…".to_owned(),
                percent => format!("Checking, {percent}%."),
            },
            State::Stopped if has_older => "Stopped. These are the findings of the run before.".to_owned(),
            State::Stopped => "Stopped before the end, so nothing is known yet.".to_owned(),
            State::Failed(why) => format!("The {subject} was not checked. {why}"),
            State::Done if is_old => String::new(),
            State::Done => return None,
        };
        let old = if is_old {
            format!("The {subject} has changed since these were found. ")
        } else {
            String::new()
        };
        Some((old + &state).trim_end().to_owned())
    }

    /// What was left out of a set, in sentences: what the checks could not do, and what was not read of the files.
    pub(crate) fn not_checked(&self, set: Set) -> Vec<&str> {
        let checking = self.checks.of(set);
        if checking.findings.is_none() {
            return vec![];
        }
        let others = match set {
            Set::Board => "Schematic: ",
            Set::Schematic => "Board: ",
        };
        let unread = self
            .design
            .demands
            .unread
            .iter()
            .filter(|note| !note.starts_with(others));
        let old = "Copper areas are out of date, so what was found about them may be wrong.";
        let old = (set == Set::Board && self.areas_are_old() && !self.will_refill()).then_some(old);
        let known = checking.missed.iter().chain(unread).map(String::as_str);
        old.into_iter().chain(known).collect()
    }

    /// The marks and words of the status bar.
    pub(crate) fn checks_status(&self) -> Vec<(Hsla, bool, String)> {
        let theme = &self.theme;
        let sets: Vec<Set> = Set::ALL.into_iter().filter(|set| self.can_check(*set)).collect();
        let grey = |words: String| vec![(theme.ink3, false, words)];
        if sets.is_empty() {
            return grey("Nothing to check".to_owned());
        }
        let is = |test: fn(&State) -> bool| sets.iter().any(|set| test(&self.checks.of(*set).state));
        if is(|state| matches!(state, State::Running(_))) {
            let percent = sets.iter().filter_map(|set| match &self.checks.of(*set).state {
                State::Running(running) if running.percent > 0 => Some(running.percent),
                _ => None,
            });
            return grey(
                percent
                    .min()
                    .map_or("Checking".to_owned(), |percent| format!("Checking {percent}%")),
            );
        }
        let but = if is(|state| matches!(state, State::Failed(_))) {
            Some("checks failed")
        } else if sets.iter().any(|set| self.is_out_of_date(*set)) {
            Some("out of date")
        } else if is(|state| matches!(state, State::Stopped)) {
            Some("checks stopped")
        } else if is(|state| matches!(state, State::Never)) {
            Some("no checks run")
        } else if sets.iter().any(|set| !self.not_checked(*set).is_empty()) {
            Some("not all checked")
        } else {
            None
        };
        let found: Vec<_> = sets
            .iter()
            .filter_map(|set| self.checks.of(*set).findings.as_ref())
            .collect();
        let but = but.map(str::to_owned);
        if found.is_empty() {
            return grey(but.map_or(String::new(), |but| capital(&but)));
        }
        let errors: usize = found.iter().map(|found| found.errors).sum();
        let warnings: usize = found.iter().map(|found| found.warnings).sum();
        if errors + warnings == 0 && but.is_none() {
            return vec![(theme.ok, false, "No errors".to_owned())];
        }
        let mut out = vec![
            (
                if errors > 0 { theme.err } else { theme.ink3 },
                true,
                counted(errors, "error"),
            ),
            (
                if warnings > 0 { theme.warn } else { theme.ink3 },
                false,
                counted(warnings, "warning"),
            ),
        ];
        out.extend(but.map(|but| (theme.ink3, false, capital(&but))));
        out
    }
}

fn counted(count: usize, name: &str) -> String {
    match count {
        1 => format!("1 {name}"),
        _ => format!("{count} {name}s"),
    }
}

pub(crate) fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters
        .next()
        .map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}
