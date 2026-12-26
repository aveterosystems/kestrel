//! Limiting the table of nets to one group of the Design panel.

use std::sync::Arc;

use ecad_model::NetId;
use gpui::{AnyElement, Context, IntoElement, Window, prelude::*};

use crate::{
    layout::TableTab,
    panels::browse::{
        BrowseTab,
        groups::{Group, TO_ROUTE},
    },
    widgets::filter_chip,
    workspace::Workspace,
};

/// The nets that the table is limited to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Only {
    /// The group they are.
    pub key: String,
    pub name: String,
    /// In the order of their numbers.
    pub nets: Arc<Vec<NetId>>,
}

impl Only {
    fn new(group: &Group) -> Self {
        let mut nets: Vec<NetId> = group.entries.iter().map(|entry| NetId(entry.id)).collect();
        nets.sort_unstable();
        Self {
            key: group.key.clone(),
            name: group.name.clone(),
            nets: Arc::new(nets),
        }
    }
}

impl Workspace {
    /// The nets that a table is limited to.
    pub(super) fn only_in(&self, tab: TableTab) -> Option<&Only> {
        self.tables.only.as_ref().filter(|_| tab == TableTab::Nets)
    }

    /// Shows the table of nets with only those of a group. That of the nets to route can be asked for without any.
    pub(crate) fn show_only_nets(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.tables.only = self.net_group(key);
        self.tables.asks.remove(&TableTab::Nets);
        self.show_table(TableTab::Nets, window, cx);
    }

    /// Goes by the groups as they are now. A group that has gone limits nothing.
    pub(crate) fn follow_net_filter(&mut self) {
        if let Some(only) = self.tables.only.take() {
            self.tables.only = self.net_group(&only.key);
        }
    }

    fn net_group(&self, key: &str) -> Option<Only> {
        let groups = &self.browser.groups[BrowseTab::Nets as usize];
        let none_to_route = || Only {
            key: TO_ROUTE.to_owned(),
            name: "To route".to_owned(),
            nets: Arc::default(),
        };
        let found = groups.iter().find(|group| group.key == key).map(Only::new);
        found.or_else(|| (key == TO_ROUTE).then(none_to_route))
    }

    /// What the table is limited to, which a click takes away.
    pub(super) fn only_chip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let only = self.tables.only.as_ref()?;
        let chip = filter_chip("only", only.name.clone(), &self.theme);
        let clear = cx.listener(|this, _, _, cx| {
            this.tables.only = None;
            cx.notify();
        });
        Some(chip.debug_selector(|| "only".into()).on_click(clear).into_any_element())
    }
}
