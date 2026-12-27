//! The proposal in the Assistant panel: what changes, what that comes to, and the two buttons. Over the board there is a
//! switch between the board as it is and as it would be.

use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Stateful, Styled, div, prelude::*, px};

use super::work::Figures;
use crate::{
    theme::Theme,
    widgets::{Compared, Seg, button, choice, compared, main_button, seg},
    workspace::Workspace,
};

/// How high the list of changes gets before it scrolls.
const LIST: f32 = 190.;

impl Workspace {
    /// The card, if there is anything to decide on.
    pub(crate) fn proposal_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let open = self.proposals.open.as_ref()?;
        let theme = &self.theme;
        let title = match open.said.len() {
            1 => "1 change".to_owned(),
            count => format!("{count} changes"),
        };
        let grey = |words: String| div().text_size(px(12.)).text_color(theme.ink3).child(words);
        let fits = self.proposal_fits();
        let below: Vec<AnyElement> = match &open.figures {
            _ if !fits => vec![
                grey("The board has changed since. Do these again on the board as it is now.".into())
                    .into_any_element(),
            ],
            None => vec![grey("Checking…".into()).into_any_element()],
            Some(Err(why)) => vec![grey(format!("Not checked. {why}")).into_any_element()],
            Some(Ok(figures)) => {
                let mut rows = table(figures, theme);
                let missed = &figures[1].count.missed;
                if !missed.is_empty() {
                    rows.push(
                        grey(format!("Not checked: {}", missed.join(" ")))
                            .mt(px(4.))
                            .into_any_element(),
                    );
                }
                rows
            }
        };
        let accept = match fits {
            true => main_button("acceptproposal", "Accept", theme)
                .on_click(cx.listener(|this, _, _, cx| this.accept_proposal(cx))),
            false => main_button("acceptproposal", "Do again", theme)
                .on_click(cx.listener(|this, _, _, cx| this.do_again(cx))),
        };
        let reject =
            button("rejectproposal", "Reject", theme).on_click(cx.listener(|this, _, _, cx| this.reject_proposal(cx)));
        let card = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(6.))
            .p(px(10.))
            .rounded(px(10.))
            .border_1()
            .border_color(theme.line)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(self.proposed_changes(&open.said))
            .child(div().children(below))
            .child(div().flex().gap(px(6.)).mt(px(2.)).child(accept).child(reject));
        Some(card)
    }

    /// Each change with its number.
    fn proposed_changes(&self, said: &[String]) -> Stateful<Div> {
        let theme = &self.theme;
        let line = |(at, words): (usize, &String)| {
            let number = div()
                .flex_none()
                .w(px(16.))
                .text_color(theme.ink3)
                .child((at + 1).to_string());
            div()
                .flex()
                .child(number)
                .child(div().flex_1().min_w_0().child(words.clone()))
        };
        div()
            .id("proposed changes")
            .flex()
            .flex_col()
            .gap(px(3.))
            .max_h(px(LIST))
            .overflow_y_scroll()
            .children(said.iter().enumerate().map(line))
    }

    /// The switch over the board, while there is a proposal to look at.
    pub(crate) fn proposal_switch(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let theme = &self.theme;
        let list = vec![choice("Now"), choice("Proposed")];
        let on = Some(usize::from(self.is_trying()));
        let pick = |this: &mut Self, at: usize, _: &mut _, cx: &mut Context<Self>| this.show_proposal(at == 1, cx);
        self.has_proposal().then(|| {
            seg("proposal", Seg::Plain, list, on, theme, cx, pick)
                .aria_label("Board with or without the proposal")
                .rounded(px(9.))
                .bg(theme.float.opacity(0.88))
                .shadow(theme.edge())
                .occlude()
        })
    }
}

fn table([now, after]: &[Figures; 2], theme: &Theme) -> Vec<AnyElement> {
    let row = |name: &'static str, figure: fn(&Figures) -> usize, is_fault: bool| Compared {
        name: name.into(),
        before: Some(figure(now) as f64),
        after: Some(figure(after) as f64),
        digits: 0,
        is_fault,
    };
    let rows = vec![
        row("To route", |of| of.size.open, true),
        row("Errors", |of| of.count.errors, true),
        row("Warnings", |of| of.count.warnings, true),
        row("Tracks, mm", |of| (of.size.tracks / 1_000_000) as usize, false),
        row("Vias", |of| of.size.vias, false),
    ];
    compared(["Now", "After"], rows, theme)
}
