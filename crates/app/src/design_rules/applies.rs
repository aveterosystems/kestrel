//! Every rule about the gap between two objects, and the one that holds.

use std::sync::Arc;

use ecad_rules::{Rules, Step, Trail, Unruled};
use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use super::{pair::Found, words::name_of};
use crate::{
    checks::{board_item, capital},
    widgets::marked,
    workspace::{View, Workspace},
};

impl Workspace {
    pub(super) fn what_applies(&mut self, rules: &Arc<Rules>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.measure_pair(rules, cx);
        let pair = &self.design_rules.pair;
        let ask = match pair.items.len() {
            _ if self.view == View::Schematic => "Open the board and click two objects.",
            1 => "Click the other object.",
            _ => "Click two objects on the board.",
        };
        let mut body = vec![self.rules_note(ask)];
        let items = pair.items.iter().filter_map(|id| id.find(rules.board()));
        body.extend(items.map(|item| self.object_line(board_item(&self.design, item))));
        if let Some(found) = &pair.found {
            body.extend(match &found.trail {
                Err(why) => vec![self.rules_note(unruled(*why))],
                Ok(trail) => vec![self.needed(found, trail), self.rule_steps(rules, trail)],
            });
        }
        body
    }

    fn object_line(&self, name: String) -> AnyElement {
        div()
            .mx(px(14.))
            .mt(px(4.))
            .px(px(9.))
            .py(px(5.))
            .rounded(px(7.))
            .bg(self.theme.field)
            .child(div().truncate().child(marked(name)))
            .into_any_element()
    }

    /// How far apart the two are, and what is asked for.
    fn needed(&self, found: &Found, trail: &Trail) -> AnyElement {
        let theme = &self.theme;
        let show = |length: f64| self.unit().full(length, 3);
        let ink = if found.is_too_close() { theme.err } else { theme.ok };
        let apart = found.distance.map(|distance| {
            let figure = div()
                .text_size(px(22.))
                .line_height(px(28.))
                .font_weight(FontWeight::SEMIBOLD);
            figure.text_color(ink).child(show(distance))
        });
        let needs = format!("{}, needs {}", name_of(trail.constraint), show(trail.least as f64));
        div()
            .px(px(14.))
            .pt(px(10.))
            .pb(px(6.))
            .children(apart)
            .child(div().text_color(theme.ink2).child(needs))
            .into_any_element()
    }

    /// The rules from the strongest on, with the one that holds marked.
    fn rule_steps(&self, rules: &Rules, trail: &Trail) -> AnyElement {
        let steps = trail.steps.iter().enumerate();
        let lines = steps.map(|(n, step)| self.rule_step(rules, step, n == trail.holds));
        div().px(px(8.)).children(lines).into_any_element()
    }

    fn rule_step(&self, rules: &Rules, step: &Step, holds: bool) -> Div {
        let theme = &self.theme;
        let value = match step.fits {
            true => self.unit().full(step.least as f64, 3),
            false => "Doesn't fit".to_owned(),
        };
        let name = capital(&rules.explain(step.from));
        let holding = holds.then(|| div().flex_none().text_size(px(11.5)).child("Holds"));
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(27.))
            .px(px(6.))
            .rounded(px(6.))
            .when(holds, |s| {
                s.bg(theme.pick)
                    .text_color(theme.pick_ink)
                    .font_weight(FontWeight::MEDIUM)
            })
            .when(!holds, |s| {
                s.text_color(if step.fits { theme.ink2 } else { theme.ink3 })
            })
            .child(div().flex_1().min_w_0().truncate().child(marked(name)))
            .children(holding)
            .child(div().flex_none().child(value))
    }
}

fn unruled(why: Unruled) -> &'static str {
    match why {
        Unruled::SameNet => "Same net. They may touch.",
        Unruled::Apart => "On no layer together. No clearance applies.",
        Unruled::Nothing => "No rule asks for a gap between these two.",
    }
}
