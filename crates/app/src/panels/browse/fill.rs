//! The groups of the design as it is now, and the rows of them that are on show.

use ecad_needs::Circuit;
use gpui::{App, Context};

use crate::{
    design::names::is_found,
    panels::browse::{
        BrowseKind, BrowseTab,
        groups::{TO_ROUTE, matches, rows},
        nets::{Known, net_groups, to_route},
        parts::part_groups,
    },
    workspace::Workspace,
};

impl Workspace {
    /// Puts the parts and nets of the design in groups.
    pub(crate) fn fill_browser(&mut self, cx: &mut Context<Self>) {
        self.browser.pairs = ecad_rules::pairs(&self.design.board);
        self.browser.signals = self.find_signals();
        let known = Known {
            supplies: Circuit::read(&self.design.board, &self.design.schematic)
                .supply_nets(self.simulation.rails.iter().map(|rail| rail.net)),
            pairs: &self.browser.pairs,
            signals: &self.browser.signals,
        };
        self.browser.groups = [part_groups(&self.design), net_groups(&self.design, &known), vec![]];
        self.fill_to_route(cx);
        self.fill_part_names();
    }

    /// Lists again what is left to route, which changes with every track.
    pub(crate) fn fill_to_route(&mut self, cx: &mut Context<Self>) {
        let open = to_route(&self.design, self.connections.as_deref());
        let nets = &mut self.browser.groups[BrowseTab::Nets as usize];
        nets.retain(|group| group.key != TO_ROUTE);
        nets.splice(0..0, open);
        self.follow_net_filter();
        self.list_rows(cx);
    }

    /// Works out which rows are on show, after a change to what is typed, folded or looked at.
    pub(crate) fn list_rows(&mut self, cx: &mut Context<Self>) {
        let ask = self.browse_ask(cx);
        let browser = &self.browser;
        let tab = browser.tab as usize;
        let (mut shown, mut things, mut elsewhere) = (vec![], vec![], 0);
        if self.in_library_editor() {
            let all = 0..self.library_row_count() as u32;
            things = all.filter(|&i| ask.is_empty() || self.thing_matches(i, &ask)).collect();
        } else {
            shown = rows(&browser.groups[tab], &ask, |key| self.is_group_open(key));
            if !ask.is_empty() {
                elsewhere = matches(&browser.groups[browser.tab.other() as usize], &ask);
            }
        }
        (self.browser.rows, self.browser.things, self.browser.elsewhere) = (shown, things, elsewhere);
        cx.notify();
    }

    fn thing_matches(&self, i: u32, ask: &str) -> bool {
        let text = self.library_row_text(i as usize);
        text.is_some_and(|(name, what)| is_found(&name, ask) || is_found(&what, ask))
    }

    /// What was typed to look for, in lower case.
    pub(super) fn browse_ask(&self, cx: &App) -> String {
        self.inputs.browse.read(cx).value().trim().to_lowercase()
    }

    pub(crate) fn browse_kind(&self) -> BrowseKind {
        match self.browser.tab {
            _ if self.in_footprint() => BrowseKind::Footprint,
            _ if self.in_symbol() => BrowseKind::Symbol,
            BrowseTab::Parts => BrowseKind::Parts,
            BrowseTab::Nets => BrowseKind::Nets,
            BrowseTab::Rules => BrowseKind::Rules,
        }
    }

    /// How many rows the list has.
    pub(super) fn browse_len(&self) -> usize {
        self.browser.rows.len() + self.browser.things.len()
    }
}
