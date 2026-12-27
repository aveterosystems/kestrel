//! Finding a setting on any page by its name, its choices or what it is about.

use gpui::{Context, Window, prelude::*};

use super::{Group, PAGES, Row, SettingsPage};
use crate::{widgets::link, workspace::Workspace};

impl Workspace {
    /// What is searched for, in small letters.
    pub(super) fn settings_asked(&self, cx: &Context<Self>) -> String {
        self.inputs.settings.read(cx).value().trim().to_lowercase()
    }

    /// All that match, under the names of their pages.
    pub(super) fn settings_found(&mut self, ask: &str, window: &mut Window, cx: &mut Context<Self>) -> Vec<Group> {
        let mut found = vec![];
        for (page, page_name) in PAGES {
            for group in self.settings_groups(page, window, cx) {
                let about = format!("{page_name} {}", group.name);
                let rows = group.rows.into_iter();
                let rows: Vec<_> = rows
                    .filter(|row| matches(ask, &format!("{about} {} {}", row.name, row.words)))
                    .collect();
                if !rows.is_empty() {
                    let name = match *group.name == *page_name {
                        true => page_name.to_owned(),
                        false => format!("{page_name} › {}", group.name),
                    };
                    found.push(Group::new(name, rows));
                }
            }
        }
        found.extend(self.shortcuts_found(ask, cx));
        found
    }

    /// The way to the shortcuts, with the same words asked there.
    fn shortcuts_found(&self, ask: &str, cx: &mut Context<Self>) -> Option<Group> {
        let count: usize = self.shortcut_groups(ask).iter().map(|(_, list)| list.len()).sum();
        let is_page = matches(ask, "shortcuts keys keyboard");
        if count == 0 && !is_page {
            return None;
        }
        let words = if is_page { String::new() } else { ask.to_owned() };
        let shows = match (is_page, count) {
            (true, _) => "Show all".to_owned(),
            (false, count) => format!("Show {count}"),
        };
        let to = link("toShortcuts", shows, &self.theme).on_click(cx.listener(move |this, _, window, cx| {
            let words = words.clone();
            this.inputs
                .keys
                .update(cx, |input, cx| input.set_value(words, window, cx));
            this.inputs
                .settings
                .update(cx, |input, cx| input.set_value("", window, cx));
            this.show_settings_page(SettingsPage::Shortcuts, cx);
        }));
        Some(Group::new("Shortcuts", vec![Row::new("Commands that match", to)]))
    }
}

/// Whether each word that is asked for is in there.
fn matches(ask: &str, words: &str) -> bool {
    let words = words.to_lowercase();
    ask.split_whitespace().all(|word| words.contains(word))
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn every_word_has_to_be_there_in_any_order() {
        let row = "Routing Tracks Corners 45° Rounded";
        assert!(matches("corners track", row) && matches("45", row) && matches("", row));
        assert!(!matches("corners wires", row));
    }
}
