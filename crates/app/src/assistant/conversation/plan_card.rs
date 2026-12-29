//! The plan in the conversation: its stages with a tick for what is done and the time each took, what was settled for
//! them, and whether the assistant stops after each. Below the work is the button for the next stage.

use std::time::{Duration, Instant};

use gpui::{Context, Div, FontWeight, ParentElement, Stateful, Styled, Window, div, prelude::*, px};

use super::{Plan, Stands, view::dot, work::lasted};
use crate::{
    assistant::start::grey,
    panels::section::caret,
    widgets::{icon, icons, main_button, press, tick},
    workspace::Workspace,
};

/// How high the line of a stage is.
const LINE: f32 = 25.;

impl Workspace {
    pub(super) fn plan_card(&self, plan: &Plan, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let now = self
            .assistant
            .talk
            .waits_since()
            .unwrap_or(cx.background_executor().now());
        let done = plan.stages.iter().filter(|stage| stage.stands != Stands::Open).count();
        let title = div()
            .flex()
            .justify_between()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Plan"))
            .child(grey(format!("{done} of {}", plan.stages.len()), theme));
        let mut card = div()
            .flex()
            .flex_col()
            .px(px(10.))
            .py(px(8.))
            .rounded(px(10.))
            .border_1()
            .border_color(theme.line)
            .child(title);
        for at in 0..plan.stages.len() {
            card = card.child(self.stage_line(plan, at, now, window, cx));
            if self.is_stage_open(plan, at) {
                let settled = plan.stages[at].settled.iter();
                let lines = settled.map(|line| grey(line.clone(), theme).text_size(px(12.)));
                card = card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .pl(px(21.))
                        .pb(px(4.))
                        .children(lines),
                );
            }
        }
        if plan.is_over() {
            return card;
        }
        let stops = self.settings.assistant_stops;
        let choice = tick("stops", "Stop after each stage", stops, theme)
            .on_click(cx.listener(move |this, _, _, cx| this.set_stops(!stops, cx)));
        card.child(
            div()
                .flex()
                .mt(px(4.))
                .pt(px(4.))
                .border_t_1()
                .border_color(theme.line)
                .child(choice),
        )
    }

    /// What was settled shows for the stage that is worked on, unless the user has folded it.
    fn is_stage_open(&self, plan: &Plan, at: usize) -> bool {
        let chosen = self.assistant.open_stages.get(&at).copied();
        !plan.stages[at].settled.is_empty() && chosen.unwrap_or(plan.current() == Some(at))
    }

    fn stage_line(
        &self,
        plan: &Plan,
        at: usize,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let stage = &plan.stages[at];
        let is_open = self.is_stage_open(plan, at);
        let (is_now, is_done) = (plan.current() == Some(at), stage.stands != Stands::Open);
        let mark = div().flex_none().size(px(14.)).flex().items_center().justify_center();
        let mark = match is_done && !is_now {
            true => mark.child(icon(icons::TICK).size(px(14.))),
            false if is_now => mark.child(dot(theme.gold)),
            false => mark.child(dot(theme.line)),
        };
        let took = plan.time_of(at, now);
        let line = press(("stage", at), stage.title.clone(), theme)
            .group("stage")
            .w_full()
            .min_h(px(LINE))
            .gap(px(7.))
            .rounded(px(6.))
            .when(!is_now, |s| s.text_color(theme.ink2))
            .child(mark)
            .child(div().flex_1().min_w_0().truncate().child(stage.title.clone()))
            .when(took >= Duration::from_secs(1), |s| {
                s.child(grey(lasted(took), theme).flex_none().text_size(px(12.)))
            });
        if stage.settled.is_empty() {
            return line.cursor_default();
        }
        let fold = caret(("stage caret", at).into(), !is_open, "stage", theme, window, cx);
        line.aria_expanded(is_open)
            .child(fold)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.assistant.open_stages.insert(at, !is_open);
                cx.notify();
            }))
    }

    /// The way on to the next stage, once there is nothing else to do first.
    pub(super) fn go_on_button(&self, cx: &mut Context<Self>) -> Option<Div> {
        let stage = self.stage_to_go_on_with()?;
        let button = main_button("goon", format!("Go on: {}", stage.title), &self.theme)
            .on_click(cx.listener(|this, _, _, cx| this.go_on_with_plan(cx)));
        Some(div().flex().child(button))
    }
}
