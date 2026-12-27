//! The box at the foot of the panel: what is selected, the question, and the button that sends it or stops the answer.

use gpui::{AnyElement, Context, Div, Focusable, ParentElement, Styled, Window, div, prelude::*, px};
use gpui_base::input::Textarea;

use super::start::grey;
use crate::{
    widgets::{filter_chip, icon, icons, press, tip},
    workspace::Workspace,
};

impl Workspace {
    /// Says in the empty box what it is for now.
    pub(super) fn show_hint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hint = self.box_hint();
        if self.assistant.hinted != hint {
            self.assistant.hinted = hint;
            self.inputs
                .ask
                .update(cx, |input, cx| input.set_placeholder(hint, window, cx));
        }
    }

    pub(super) fn ask_box(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let input = &self.inputs.ask;
        let is_focused = input.read(cx).focus_handle(cx).is_focused(window);
        // It doesn't go along with an answer.
        let chip = self
            .asked_with()
            .filter(|_| self.assistant.talk.open_questions().is_none());
        let chip = chip.map(|name| {
            let out = format!("Leave {} out", ecad_text::plain(&name));
            filter_chip("askedwith", name, theme)
                .aria_label(out)
                .self_start()
                .h(px(22.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.assistant.left_out = Some(this.selection.clone());
                    cx.notify();
                }))
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(4.))
            .mx(px(8.))
            .mb(px(8.))
            .pl(px(10.))
            .pr(px(6.))
            .pt(px(8.))
            .pb(px(6.))
            .rounded(px(10.))
            .border_1()
            .border_color(if is_focused { theme.act } else { theme.line })
            .bg(theme.field)
            .children(chip)
            .child(div().w_full().child(Textarea::new(input)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.under_the_box(cx))
                    .child(self.send_button(cx)),
            )
    }

    /// Which model answers, or what is to be done before one can.
    fn under_the_box(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.assistant.account.before_asking(self.agent_kind()) {
            Some(words) => grey(words, &self.theme).text_size(px(12.)).into_any_element(),
            None => self.model_chooser(cx).into_any_element(),
        }
    }

    /// Sends the question. While there is nothing to send and work is under way, it stops that.
    fn send_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let is_empty = self.inputs.ask.read(cx).value().trim().is_empty() || !self.can_ask();
        let talk = &self.assistant.talk;
        let stops = talk.is_busy() && is_empty;
        let (name, picture, keys) = match stops {
            true if talk.is_stopping() => ("Stopping…", icons::STOP, ""),
            true => ("Stop", icons::STOP, ""),
            false => ("Send", icons::UP, "Enter"),
        };
        let (ground, ink) = match (stops, is_empty) {
            (false, false) => (theme.act, theme.act_ink),
            _ => (theme.thumb, theme.ink),
        };
        press("send", name, theme)
            .flex_none()
            .justify_center()
            .size(px(26.))
            .rounded(px(8.))
            .bg(ground)
            .text_color(ink)
            .when(talk.is_stopping() && is_empty, |s| s.opacity(0.5))
            .child(icon(picture).size(px(16.)))
            .tooltip(tip(theme, name, keys.to_owned()))
            .on_click(cx.listener(move |this, _, window, cx| match stops {
                true => {
                    this.stop_assistant(cx);
                    // The next thing to do is often to say it better.
                    this.inputs.ask.update(cx, |input, cx| input.focus(window, cx));
                }
                false => this.ask_assistant(window, cx),
            }))
    }
}
