//! The lines of the list: the kinds of change, and the changes themselves.

use ecad_update::{Kind, Proposal};
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Role, Stateful, Styled, div, prelude::*, px,
};

use super::review::{Line, Review};
use crate::{
    widgets::{switch, wash},
    workspace::Workspace,
};

/// How high a line is, as all are.
pub(super) const LINE: f32 = 26.;

/// How wide a switch is, and what is free beside it.
const SWITCH: f32 = 26.;

impl Workspace {
    pub(super) fn update_line(&self, at: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let review = self.board_update.review.as_ref()?;
        Some(match *review.lines.get(at)? {
            Line::Kind(kind) => self.change_kind_line(review, kind, cx).into_any_element(),
            Line::Change(at) => self.change_line(review, at, cx)?.into_any_element(),
        })
    }

    fn change_kind_line(&self, review: &Review, kind: Kind, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let title = kind.title();
        let count = div()
            .flex_1()
            .font_weight(FontWeight::NORMAL)
            .text_size(px(12.))
            .text_color(theme.ink3)
            .child(review.count(kind).to_string());
        line()
            .pt(px(4.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(title)
            .child(count)
            .children(review.has_all(kind).map(|on| {
                switch(("kind", kind as usize), format!("{title}: all"), on, theme)
                    .debug_selector(|| format!("all {title}"))
                    .on_click(cx.listener(move |this, _, _, cx| this.accept_kind(kind, !on, cx)))
            }))
    }

    fn change_line(&self, review: &Review, at: usize, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let theme = &self.theme;
        let proposal = review.proposal(at)?;
        let is_chosen = review.chosen == Some(at);
        let on = review.is_accepted(at);
        let subject = proposal.subject.clone();
        let selector = subject.clone();
        let ink = if proposal.obstacle.is_some() {
            theme.ink3
        } else {
            theme.ink
        };
        let note = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_right()
            .text_size(px(12.))
            .text_color(theme.ink3)
            .child(note(proposal).to_owned());
        let mark = match proposal.obstacle {
            Some(_) => div().flex_none().w(px(SWITCH)).into_any_element(),
            None => switch(("accept", at), format!("{subject}, {}", proposal.note), on, theme)
                .debug_selector(|| format!("accept {subject}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    // Only the switch is meant, and not the line under it.
                    cx.stop_propagation();
                    this.accept_change(at, !on, cx);
                }))
                .into_any_element(),
        };
        let row = line()
            .id(("change", at))
            .role(Role::ListBoxOption)
            .aria_label(format!("{subject}. {}", proposal.meaning))
            .aria_selected(is_chosen)
            .debug_selector(|| format!("change {selector}"))
            .rounded(px(6.))
            .cursor_pointer()
            .text_color(if is_chosen { theme.pick_ink } else { ink })
            .when(is_chosen, |s| s.bg(theme.pick))
            .when(!is_chosen, |s| s.child(wash(theme.raised, 6.)))
            .on_click(cx.listener(move |this, _, _, cx| this.choose_change(at, cx)))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .max_w(px(180.))
                    .truncate()
                    .child(subject.clone()),
            )
            .child(note)
            .child(mark);
        Some(row)
    }
}

/// What is said beside a change: what it does, or why it cannot be made.
fn note(proposal: &Proposal) -> &str {
    proposal.obstacle.as_deref().unwrap_or(&proposal.note)
}

fn line() -> Div {
    div()
        .relative()
        .flex()
        .items_center()
        .gap(px(9.))
        .w_full()
        .h(px(LINE))
        .px(px(8.))
}
