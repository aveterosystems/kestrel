//! How the checks stand, as the tables and the status bar say it. A design counts as free of errors only when
//! everything was checked.

use super::{CheckMark, MarkShape, Set, State};
use crate::workspace::Workspace;

impl Workspace {
    /// How a set stands if there is more to say than what it found.
    pub(crate) fn checks_state(&self, set: Set) -> Option<String> {
        let checking = self.checks.of(set);
        let (subject, has_older) = (set.subject(), checking.findings.is_some());
        let is_old = self.is_out_of_date(set);
        let state = match &checking.state {
            _ if !self.can_check(set) => format!("No {subject} to check."),
            _ if set == Set::Board && self.will_refill() => "Waiting for the copper areas to fill…".to_owned(),
            State::Never => "Checks haven't been run.".to_owned(),
            State::Running(running) => match running.percent {
                0 => "Checking…".to_owned(),
                percent => format!("Checking, {percent}%."),
            },
            State::Stopped if has_older => "Stopped. Showing the previous results.".to_owned(),
            State::Stopped => "Stopped. No results yet.".to_owned(),
            State::Failed(why) => format!("Couldn't check the {subject}. {why}"),
            State::Done if is_old => String::new(),
            State::Done => return None,
        };
        let old = if is_old {
            format!("The {subject} has changed since the last check. ")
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
        let old = "Copper areas are out of date, so results for them may be wrong.";
        let old = (set == Set::Board && self.areas_are_old() && !self.will_refill()).then_some(old);
        let known = checking.missed.iter().chain(unread).map(String::as_str);
        old.into_iter().chain(known).collect()
    }

    /// The marks and words of the status bar and of the properties.
    pub(crate) fn checks_status(&self) -> Vec<CheckMark> {
        let theme = &self.theme;
        let sets: Vec<Set> = Set::ALL.into_iter().filter(|set| self.can_check(*set)).collect();
        let grey = |words: String| vec![CheckMark::state(theme.ink3, words)];
        if sets.is_empty() {
            return grey("Nothing to check".to_owned());
        }
        let is_running = sets.iter().any(|set| self.checks.of(*set).is_running());
        let is_partial = sets.iter().any(|set| !self.not_checked(*set).is_empty());
        let but = self.more_to_say(&sets);
        let found: Vec<_> = sets
            .iter()
            .filter_map(|set| self.checks.of(*set).findings.as_ref())
            .collect();
        if found.is_empty() {
            return grey(but.map_or(String::new(), |but| capital(&but)));
        }
        let errors: usize = found.iter().map(|found| found.errors).sum();
        let warnings: usize = found.iter().map(|found| found.warnings).sum();
        if errors + warnings == 0 {
            match but {
                None => return vec![CheckMark::state(theme.ok, "No errors".to_owned())],
                Some(checking) if is_running && !is_partial => return grey(capital(&checking)),
                Some(_) => {}
            }
        }
        let mut out = vec![
            CheckMark {
                colour: if errors > 0 { theme.err } else { theme.ink3 },
                shape: MarkShape::Dot,
                count: Some(errors),
                words: counted(errors, "error"),
            },
            CheckMark {
                colour: if warnings > 0 { theme.warn } else { theme.ink3 },
                shape: MarkShape::Triangle,
                count: Some(warnings),
                words: counted(warnings, "warning"),
            },
        ];
        // Always something, so that a check that runs again only changes the words.
        let state = but.unwrap_or("all checked".to_owned());
        out.push(CheckMark::state(theme.ink3, capital(&state)));
        out
    }

    /// What there is to say of the checks besides what they found, if anything.
    fn more_to_say(&self, sets: &[Set]) -> Option<String> {
        let is = |test: fn(&State) -> bool| sets.iter().any(|set| test(&self.checks.of(*set).state));
        let words = if is(|state| matches!(state, State::Running(_))) {
            let percent = sets.iter().filter_map(|set| match &self.checks.of(*set).state {
                State::Running(running) if running.percent > 0 => Some(running.percent),
                _ => None,
            });
            return Some(
                percent
                    .min()
                    .map_or("checking".to_owned(), |percent| format!("checking {percent}%")),
            );
        } else if is(|state| matches!(state, State::Failed(_))) {
            "checks failed"
        } else if sets.iter().any(|set| self.is_out_of_date(*set)) {
            "out of date"
        } else if is(|state| matches!(state, State::Stopped)) {
            "checks stopped"
        } else if is(|state| matches!(state, State::Never)) {
            "no checks run"
        } else if sets.iter().any(|set| !self.not_checked(*set).is_empty()) {
            "not all checked"
        } else {
            return None;
        };
        Some(words.to_owned())
    }
}

/// A count with the name of what is counted.
pub(crate) fn counted(count: usize, name: &str) -> String {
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
