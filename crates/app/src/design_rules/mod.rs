//! The design rules beside the board, as the third list of the Design panel: which there are and which goes first, what
//! two sides keep from each other, and which rule holds between two objects.
//!
//! - `list`: every rule in its order; `card`: what is said of the one that is chosen; `words`: what a rule asks for, in
//!   words
//! - `grid`: clearances by class and by object, also a page of the board setup; `typing`: its boxes; `sides`:
//!   the names of the two sides, and a drawing of them
//! - `applies`: the rules between two objects; `pair`: picking the two and measuring the gap
//! - `light`: lighting what a rule covers on the board

mod applies;
mod card;
mod grid;
mod light;
mod list;
mod pair;
mod sides;
#[cfg(test)]
mod tests;
mod typing;
mod words;

use std::sync::Arc;

use ecad_rules::{Listed, Reason, RuleKind, Rules, Sides};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    checks::capital,
    editing::typed::TypedBoxes,
    layout::Panel,
    panels::{
        browse::{BrowseKind, BrowseTab},
        section::scroller,
    },
    widgets::{Seg, choice, seg},
    workspace::Workspace,
};
use grid::Grid;
use light::Covered;
use pair::Pair;

/// The three views of the rules.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RulesTab {
    #[default]
    All,
    Clearances,
    Applies,
}

const TABS: [(RulesTab, &str); 3] = [
    (RulesTab::All, "All rules"),
    (RulesTab::Clearances, "Clearances"),
    (RulesTab::Applies, "What applies"),
];

/// The state of the panel.
#[derive(Default)]
pub(crate) struct DesignRules {
    tab: RulesTab,
    /// Every rule, for the rules it was made from.
    listed: Option<(Arc<Rules>, Arc<Vec<Listed>>)>,
    chosen: Option<Chosen>,
    /// The chosen rule is brought into sight when the list is drawn next.
    into_sight: bool,
    /// What is lit for the rule or the classes that are chosen.
    covered: Option<Covered>,
    /// The grid is by kind of object, not by class.
    by_object: bool,
    grid: Option<Grid>,
    /// The value that can be typed over.
    picked: Option<Sides>,
    /// The boxes of the panel, and with `true` those of the board setup.
    boxes: TypedBoxes<(bool, Sides)>,
    pair: Pair,
}

/// The rule that is looked at. Its number changes with the file, so its name tells which one it is.
#[derive(Clone, PartialEq)]
struct Chosen {
    from: Reason,
    kind: RuleKind,
    name: Arc<str>,
}

impl DesignRules {
    /// Puts back what was typed and not entered.
    pub(crate) fn forget_typed(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.boxes.forget(window, cx);
    }
}

impl Chosen {
    fn of(rule: &Listed) -> Self {
        Self {
            from: rule.from,
            kind: rule.kind,
            name: rule.name.clone(),
        }
    }

    /// Its place in a list, which may be another one by now.
    fn place(&self, list: &[Listed]) -> Option<usize> {
        let is_named = |rule: &Listed| rule.kind == self.kind && rule.name == self.name;
        let is_it = |rule: &Listed| rule.from == self.from && is_named(rule);
        list.iter().position(is_it).or_else(|| list.iter().position(is_named))
    }
}

impl Workspace {
    /// Opens the panel on the list of rules.
    pub(crate) fn show_rules(&mut self, cx: &mut Context<Self>) {
        self.change_layout(cx, |layout| {
            layout.show(Panel::Browse, true);
            layout.bring_up(Panel::Browse);
        });
        self.show_browse_tab(BrowseTab::Rules, cx);
        self.show_rules_tab(RulesTab::All, cx);
    }

    /// Opens the list at the rule that errors call by these words.
    pub(crate) fn show_rule(&mut self, words: &str, cx: &mut Context<Self>) {
        self.show_rules(cx);
        self.leave_rule(cx);
        let Ok(rules) = self.rules_now() else { return };
        let list = self.listed_rules(&rules);
        let is_it = |rule: &&Listed| capital(&rules.explain(rule.from)) == words;
        match list.iter().find(is_it) {
            Some(rule) => {
                self.choose_rule(rule, cx);
                self.design_rules.into_sight = true;
            }
            None => self.flash("That rule is no longer there.", cx),
        }
    }

    pub(crate) fn design_rules_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let on = TABS.iter().position(|(tab, _)| *tab == self.design_rules.tab);
        let names = TABS.iter().map(|(_, name)| choice(*name)).collect();
        let pick = |this: &mut Self, i: usize, _: &mut Window, cx: &mut Context<Self>| {
            this.show_rules_tab(TABS[i].0, cx);
        };
        let tabs = seg("rulesTabs", Seg::Wide, names, on, &self.theme, cx, pick);
        let body = match self.rules_now() {
            Err(why) => vec![self.rules_note(why)],
            Ok(rules) => {
                self.cover_on_show(&rules, cx);
                match self.design_rules.tab {
                    RulesTab::All => self.all_rules(&rules, cx),
                    RulesTab::Clearances => self.clearances(false, window, cx),
                    RulesTab::Applies => self.what_applies(&rules, cx),
                }
            }
        };
        let scroll = self.scroll("rules");
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(div().flex_none().px(px(8.)).pb(px(6.)).child(tabs.w_full()))
            .child(scroller("rules", &scroll, div().pb(px(12.)).children(body)))
            .into_any_element()
    }

    fn show_rules_tab(&mut self, tab: RulesTab, cx: &mut Context<Self>) {
        if tab == RulesTab::Applies {
            self.pick_what_is_looked_at(cx);
        }
        self.design_rules.tab = tab;
        self.scroll("rules").set_offset(gpui::Point::default());
        self.rules_follow(cx);
        cx.notify();
    }

    /// Whether this view of the rules is on show.
    fn shows_rules(&self, tab: RulesTab) -> bool {
        self.design_rules.tab == tab
            && self.browse_kind() == BrowseKind::Rules
            && self.settings.layout.is_seen(Panel::Browse)
    }

    /// A line of words in the panel.
    fn rules_note(&self, words: impl Into<gpui::SharedString>) -> AnyElement {
        div()
            .px(px(14.))
            .py(px(4.))
            .text_color(self.theme.ink3)
            .child(words.into())
            .into_any_element()
    }
}
