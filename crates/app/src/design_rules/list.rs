//! Every rule in its order, and changing that order.

use std::sync::Arc;

use ecad_rules::{Listed, Reason, Rules};
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Role, Styled, canvas, div, prelude::*, px,
};

use super::{
    Chosen,
    words::{in_short, kind_name},
};
use crate::{
    routing::drawn,
    widgets::{icon_button, icons, marked, press, tip, wash},
    workspace::{Selection, Workspace, editable},
};

impl Workspace {
    // shortcut: every rule is drawn, seen or not; use a uniform list when a project has more than some hundreds.
    pub(super) fn all_rules(&mut self, rules: &Arc<Rules>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let list = self.listed_rules(rules);
        let chosen = self.design_rules.chosen.as_ref().and_then(|chosen| chosen.place(&list));
        let mut body = vec![self.rules_note("The first rule that fits holds.")];
        body.extend(self.mistakes(rules));
        let into_sight = std::mem::take(&mut self.design_rules.into_sight);
        for (n, rule) in list.iter().enumerate() {
            let row = self.rule_row(n, rule, chosen == Some(n), cx);
            body.push(match chosen == Some(n) {
                false => row.into_any_element(),
                true => div()
                    .relative()
                    .child(row)
                    .child(self.rule_card(rules, rule, cx))
                    .when(into_sight, |s| s.child(shown()))
                    .into_any_element(),
            });
        }
        body
    }

    pub(super) fn listed_rules(&mut self, rules: &Arc<Rules>) -> Arc<Vec<Listed>> {
        if let Some((of, list)) = &self.design_rules.listed
            && Arc::ptr_eq(of, rules)
        {
            return list.clone();
        }
        let list = Arc::new(rules.listed());
        self.design_rules.listed = Some((rules.clone(), list.clone()));
        list
    }

    /// What is wrong in the project's rule file, of which nothing counts until that is put right.
    fn mistakes(&self, rules: &Rules) -> Option<AnyElement> {
        let first = rules.problems().first()?;
        let words = format!(
            "The rule file has a mistake on line {}: {}. None of its rules count until it's fixed.",
            first.line, first.text
        );
        let line = div().px(px(14.)).py(px(4.)).text_color(self.theme.err);
        Some(line.child(words).into_any_element())
    }

    fn rule_row(&self, n: usize, rule: &Listed, on: bool, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let (pick, name) = (rule.clone(), rule.name.to_string());
        let kind = div().flex_none().text_size(px(11.5)).text_color(theme.ink3);
        let title = div()
            .flex()
            .items_baseline()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(marked(rule.name.to_string())),
            )
            .child(kind.child(kind_name(rule.kind)));
        let says = div()
            .truncate()
            .text_size(px(12.))
            .text_color(if on { theme.pick_ink } else { theme.ink3 })
            .child(in_short(rule, self.unit()));
        let words = press(("rule", n), name, theme)
            .debug_selector(move || format!("rule {n}"))
            .aria_selected(on)
            .role(Role::ListBoxOption)
            .flex_1()
            .min_w_0()
            .px(px(10.))
            .py(px(5.))
            .rounded(px(7.))
            .when(on, |s| s.bg(theme.pick).text_color(theme.pick_ink))
            .when(!on, |s| s.child(wash(theme.raised, 7.)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .line_height(px(17.))
                    .child(title)
                    .child(says),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.choose_rule(&pick, cx)));
        div()
            .flex()
            .items_center()
            .mx(px(4.))
            .child(words)
            .children(self.rule_arrows(n, rule, cx))
    }

    /// The arrows that change the order. Only the project's own rules have one.
    fn rule_arrows(&self, n: usize, rule: &Listed, cx: &mut Context<Self>) -> Option<Div> {
        let Reason::Rule(number) = rule.from else { return None };
        let arrow = |up: bool, can: bool, cx: &mut Context<Self>| {
            let (id, name, icon) = match up {
                true => ("ruleUp", "Move up", icons::UP),
                false => ("ruleDown", "Move down", icons::DOWN),
            };
            let button = icon_button((id, n), name, icon, true, &self.theme)
                .w(px(20.))
                .debug_selector(move || format!("{name} {n}"));
            match can {
                false => button.opacity(0.3).cursor_default(),
                true => button
                    .tooltip(tip(&self.theme, name, String::new()))
                    .on_click(cx.listener(move |this, _, _, cx| this.move_rule(number, up, cx))),
            }
        };
        let up = arrow(true, rule.can_rise, cx);
        Some(
            div()
                .flex()
                .flex_none()
                .child(up)
                .child(arrow(false, rule.can_sink, cx)),
        )
    }

    /// Looks at a rule and lights what it covers, or leaves the one that is looked at.
    pub(super) fn choose_rule(&mut self, rule: &Listed, cx: &mut Context<Self>) {
        let was = self.design_rules.chosen.take();
        self.select(self.rule_area_of(rule.from), true, cx);
        self.design_rules.chosen = Some(Chosen::of(rule)).filter(|chosen| was.as_ref() != Some(chosen));
        self.rules_follow(cx);
        cx.notify();
    }

    /// A rule area is a thing on the board, which can be selected.
    fn rule_area_of(&self, rule: Reason) -> Selection {
        match rule {
            Reason::Keepout(id) => self.with_groups(Selection::of([editable(drawn(id))])),
            _ => Selection::Nothing,
        }
    }

    fn move_rule(&mut self, number: u32, stronger: bool, cx: &mut Context<Self>) {
        let moved = self.rules_now().and_then(|rules| rules.move_rule(number, stronger));
        match moved {
            Err(why) => self.flash(why, cx),
            Ok(change) => {
                let to = if stronger { number + 1 } else { number - 1 };
                if let Some(chosen) = &mut self.design_rules.chosen {
                    chosen.from = match chosen.from {
                        Reason::Rule(n) if n == number => Reason::Rule(to),
                        Reason::Rule(n) if n == to => Reason::Rule(number),
                        other => other,
                    };
                }
                self.take_in(change, cx);
            }
        }
    }
}

/// Asks the list to scroll to where its parent is.
fn shown() -> impl IntoElement {
    canvas(|bounds, window, _| window.request_autoscroll(bounds), |_, _, _, _| {})
        .absolute()
        .inset_0()
}
