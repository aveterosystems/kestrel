//! What is said of the rule that is chosen, beneath its row.

use ecad_model::LayerSet;
use ecad_rules::{Listed, Reason, RuleKind, Rules};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::words::in_full;
use crate::{
    board_setup::SetupPage,
    checks::{Set, capital},
    layout::TableTab,
    widgets::{
        link,
        rows::{pairs, row, text},
    },
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn rule_card(&self, rules: &Rules, rule: &Listed, cx: &mut Context<Self>) -> AnyElement {
        let mut rows: Vec<_> = in_full(rule, self.unit())
            .into_iter()
            .map(|(name, figures)| row(name, capital(&figures)))
            .collect();
        rows.extend(
            rule.condition
                .as_ref()
                .map(|condition| row("For", condition.to_string())),
        );
        rows.extend(rule.layers.map(|layers| row("Layers", self.layers_in_words(layers))));
        rows.extend(self.covers_in_words().map(|words| row("Covers", words)));
        rows.extend(self.broken(rules, rule, cx).map(|value| ("Broken in".into(), value)));
        rows.extend(self.kept_in(rule, cx).map(|value| ("Kept in".into(), value)));
        div()
            .pl(px(14.))
            .pr(px(14.))
            .pt(px(4.))
            .pb(px(10.))
            .child(pairs(&self.theme, rows))
            .into_any_element()
    }

    fn layers_in_words(&self, layers: LayerSet) -> String {
        let copper: LayerSet = self.design.facts.copper.iter().copied().collect();
        if layers == copper {
            return "All copper".to_owned();
        }
        let names: Vec<&str> = layers.iter().map(|layer| self.design.layer_name(layer)).collect();
        names.join(", ")
    }

    fn covers_in_words(&self) -> Option<String> {
        let count = self.design_rules.covered.as_ref()?.count()?;
        Some(match count {
            0 => "Nothing on this board".to_owned(),
            1 => "1 object".to_owned(),
            count => format!("{count} objects"),
        })
    }

    /// How many findings say that this rule is not kept, with the way there. Nothing before the board was checked.
    fn broken(&self, rules: &Rules, rule: &Listed, cx: &mut Context<Self>) -> Option<AnyElement> {
        let findings = self.checks.of(Set::Board).findings.as_ref()?;
        let who = capital(&rules.explain(rule.from));
        let is_of_rule = |by: &str| {
            by.strip_prefix(&*who)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(" ("))
        };
        let mut broken = findings.all.iter().enumerate().filter(|(_, finding)| {
            !finding.is_accepted() && finding.rule.as_ref().is_some_and(|(by, _)| is_of_rule(by))
        });
        let Some((first, _)) = broken.next() else {
            return Some(text("No places"));
        };
        let words = match broken.count() + 1 {
            1 => "1 place".to_owned(),
            count => format!("{count} places"),
        };
        let show = link("showBroken", "Show", &self.theme)
            .debug_selector(|| "show broken".into())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show_table(TableTab::Drc, window, cx);
                this.choose_finding(Set::Board, first, cx);
            }));
        let line = div()
            .flex()
            .gap(px(8.))
            .child(div().text_color(self.theme.err).child(words));
        Some(line.child(show).into_any_element())
    }

    /// Where the rule stands, and so where it can be changed.
    fn kept_in(&self, rule: &Listed, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = match rule.from {
            Reason::Class(..) => SetupPage::Classes,
            Reason::Board => SetupPage::Limits,
            _ if matches!(rule.kind, RuleKind::Custom | RuleKind::Net) => return Some(text("The .kicad_dru file")),
            _ => return None,
        };
        let open = move |this: &mut Self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
            this.open_setup(Some(page), window, cx)
        };
        let link = link("ruleSetup", "Board setup", &self.theme).debug_selector(|| "rule setup".into());
        Some(div().flex().child(link.on_click(cx.listener(open))).into_any_element())
    }
}
