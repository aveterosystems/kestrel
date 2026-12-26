//! Which groups are folded. A group starts folded, and one that the user turned stays as they left it. Any other opens
//! while it holds what is selected on a drawing, and folds again for the next.

use std::collections::BTreeMap;

use gpui::{Context, ScrollStrategy};
use serde::{Deserialize, Serialize};

use crate::{
    panels::browse::groups::{Row, TO_ROUTE},
    workspace::Workspace,
};

/// What is kept of the panel for a project from one start to the next.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Kept {
    /// The nets were on show, not the parts.
    pub nets: bool,
    /// The groups and lines the user turned, by their keys, and whether each is open.
    pub open: BTreeMap<String, bool>,
}

impl Workspace {
    pub(super) fn is_group_open(&self, key: &str) -> bool {
        let tab = self.browser.tab as usize;
        let turned = self.browser.kept.open.get(key).copied();
        turned.unwrap_or_else(|| {
            let is_alone = matches!(&self.browser.groups[tab][..], [one] if one.key == key);
            is_alone || self.browser.opened[tab].iter().any(|open| open == key)
        })
    }

    pub(super) fn turn_group(&mut self, key: String, open: bool, cx: &mut Context<Self>) {
        self.browser.kept.open.insert(key, open);
        self.keep_browse(cx);
        self.list_rows(cx);
    }

    /// Folds or opens every group of the tab on show.
    pub(super) fn turn_all_groups(&mut self, open: bool, cx: &mut Context<Self>) {
        let browser = &mut self.browser;
        for group in &browser.groups[browser.tab as usize] {
            let lines = group.lines.iter().map(|line| &line.key);
            let keys = lines.chain([&group.key]).cloned();
            browser.kept.open.extend(keys.map(|key| (key, open)));
        }
        self.keep_browse(cx);
        self.list_rows(cx);
    }

    /// Opens the groups that hold what was selected on a drawing, and brings it into view.
    pub(crate) fn browse_selected(&mut self, cx: &mut Context<Self>) {
        self.browser.cursor = None;
        let selected = [
            self.selected_parts().first().map(|&p| p as u32),
            self.selected_net().map(|n| n.0),
        ];
        for (tab, id) in selected.into_iter().enumerate() {
            let Some(id) = id else { continue };
            let mut groups = self.browser.groups[tab].iter().filter(|group| group.key != TO_ROUTE);
            let found = groups.find_map(|group| Some((group.key.clone(), group.line_of(id)?.map(str::to_owned))));
            if let Some((group, line)) = found {
                self.browser.opened[tab] = [group].into_iter().chain(line).collect();
            }
        }
        self.list_rows(cx);
        self.show_browse_row();
    }

    /// Brings the row of what is selected into view.
    pub(super) fn show_browse_row(&self) {
        if let Some(row) = self.selected_browse_row() {
            self.browser.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
    }

    /// Goes to how the panel was left for the project that was opened.
    pub(crate) fn browse_opened(&mut self) {
        let kept = self.file.as_deref().and_then(|file| self.settings.browse.get(file));
        self.browser.kept = kept.cloned().unwrap_or_default();
        self.browser.tab = match self.browser.kept.nets {
            true => super::BrowseTab::Nets,
            false => super::BrowseTab::Parts,
        };
        self.browser.opened = Default::default();
        self.browser.cursor = None;
    }

    pub(super) fn keep_browse(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.file.clone() else { return };
        self.browser.kept.nets = self.browser.tab == super::BrowseTab::Nets;
        let settings = &mut self.settings;
        // Only those that are still listed as recent are kept.
        settings.browse.retain(|file, _| settings.recent.contains(file));
        settings.browse.insert(file, self.browser.kept.clone());
        self.save_settings_soon(cx);
    }

    /// The key of the group or line that is the heading in a row.
    pub(super) fn heading_key(&self, row: Row) -> Option<&str> {
        let groups = &self.browser.groups[self.browser.tab as usize];
        match row {
            Row::Group { at, .. } => Some(&groups.get(at)?.key),
            Row::Line { at, line, .. } => Some(&groups.get(at)?.lines.get(line)?.key),
            Row::Entry { .. } => None,
        }
    }
}
