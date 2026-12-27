//! The proposal in the Assistant panel: what changes, what that comes to, and the two buttons. Over each
//! drawing that they change there is a switch between how it is and how it would be.

use ecad_actions::Size;
use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Stateful, Styled, div, prelude::*, px};

use super::work::Figures;
use crate::{
    theme::Theme,
    widgets::{Compared, Seg, button, choice, compared, main_button, seg},
    workspace::Workspace,
};

/// How high the list of changes gets before it scrolls.
const LIST: f32 = 190.;
const TITLES: [&str; 2] = ["Now", "After"];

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
            _ if !fits => {
                vec![grey("The design has changed since. Do these again on it as it is now.".into()).into_any_element()]
            }
            None => vec![grey("Checking…".into()).into_any_element()],
            Some(Err(why)) => {
                let mut rows = compared(TITLES, self.loaded_rows(), theme);
                rows.push(grey(format!("Not checked. {why}")).into_any_element());
                rows
            }
            Some(Ok(figures)) => {
                let mut rows = table(figures, self.loaded_rows(), theme);
                let missed = figures[1].missed();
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
        let reject = button("rejectproposal", "Reject", theme).on_click(cx.listener(|this, _, window, cx| {
            this.reject_proposal(cx);
            // The box asks what should be different.
            this.focus_assistant(window, cx);
        }));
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
            .children(self.new_parts_button(cx))
            .children(self.unchecked_parts())
            .children(self.unread_parts())
            .child(div().children(below))
            .children(self.loaded_notes().filter(|_| fits))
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

    /// The switch over the board or a sheet, while there is a proposal to look at or one is being made.
    pub(crate) fn proposal_switch(&self, board: bool, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let theme = &self.theme;
        let is_live = self.is_live();
        let (list, on) = match is_live {
            true => (vec![choice("Now"), choice("Live")], self.watched().is_some()),
            false => (vec![choice("Now"), choice("Proposed")], self.is_trying()),
        };
        let on = Some(usize::from(on));
        let pick = move |this: &mut Self, at: usize, _: &mut _, cx: &mut Context<Self>| match is_live {
            true => this.watch_draft(at == 1, cx),
            false => this.show_proposal(at == 1, cx),
        };
        (is_live || self.has_proposal() && self.proposal_shows_on(board)).then(|| {
            seg("proposal", Seg::Plain, list, on, theme, cx, pick)
                .aria_label("Drawing with or without the proposal")
                .rounded(px(9.))
                .bg(theme.float.opacity(0.88))
                .shadow(theme.edge())
                .occlude()
        })
    }
}

/// The figures side by side. Only with both halves does a row have to say which it is about.
fn table([now, after]: &[Figures; 2], loaded: Vec<Compared>, theme: &Theme) -> Vec<AnyElement> {
    let row = |name: &'static str, before: usize, after: usize, is_fault: bool| Compared {
        name: name.into(),
        before: Some(before as f64),
        after: Some(after as f64),
        digits: 0,
        is_fault,
        limit: None,
    };
    let has_both = now.sheets.is_some() && now.board.is_some();
    let named = |alone: &'static str, beside: &'static str| if has_both { beside } else { alone };
    let mut rows = vec![];
    if let (Some((parts, was)), Some((parts_after, is))) = (&now.sheets, &after.sheets) {
        rows.extend([
            row("Parts", *parts, *parts_after, false),
            row(named("Errors", "Schematic errors"), was.errors, is.errors, true),
            row(named("Warnings", "Schematic warnings"), was.warnings, is.warnings, true),
        ]);
    }
    if let (Some((size, was)), Some((size_after, is))) = (&now.board, &after.board) {
        let long = |size: &Size| (size.tracks / 1_000_000) as usize;
        rows.extend([
            row("To route", size.open, size_after.open, true),
            row(named("Errors", "Board errors"), was.errors, is.errors, true),
            row(named("Warnings", "Board warnings"), was.warnings, is.warnings, true),
            row("Tracks, mm", long(size), long(size_after), false),
            row("Vias", size.vias, size_after.vias, false),
        ]);
    }
    rows.extend(loaded);
    compared(TITLES, rows, theme)
}
