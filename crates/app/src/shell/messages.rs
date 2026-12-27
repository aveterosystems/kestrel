//! What the app says near the foot of the drawings: a short message, and the keys that can follow the first of a pair.

use std::time::Instant;

use gpui::{
    AnyElement, ClipboardItem, Context, Div, FontWeight, IntoElement, ParentElement, Role, SharedString, Stateful,
    Styled, Task, Window, div, prelude::*, px,
};
use gpui_base::motion::Easing;

use crate::{
    keys::show,
    widgets::{NOTE, POP, floating, ms, press, progress, wash},
    workspace::Workspace,
};

/// A message near the foot of the drawings.
pub(crate) struct Toast {
    pub text: SharedString,
    pub at: Instant,
    pub gone: Option<Instant>,
    _timer: Task<()>,
}

impl Workspace {
    pub(crate) fn flash(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = text.into();
        // Long enough to read it: people read some 15 letters in a second.
        let time = ms(3200.max(text.chars().count() as u64 * 70));
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(t) = &mut this.toast {
                    t.gone = Some(Instant::now());
                }
                cx.notify();
            });
        });
        self.toast = Some(Toast {
            text,
            at: Instant::now(),
            gone: None,
            _timer: timer,
        });
        cx.notify();
    }

    pub(crate) fn copy(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.flash(format!("Copied {text}."), cx);
    }

    /// What can follow the first key of a pair.
    pub(crate) fn hint_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let held = self.held.as_ref()?;
        let theme = &self.theme;
        let p = progress(held.since, 280, window, cx);
        let list = self.keys.after(&held.keys, |c| self.applies_here(c));
        let bar = floating(theme, NOTE)
            .id("hint")
            .debug_selector(|| "keys that follow".into())
            .role(Role::Status)
            .aria_label("Next key")
            .occlude()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(4.))
            .gap_y(px(2.))
            .max_w(px(760.))
            .px(px(7.))
            .py(px(6.))
            .child(
                div()
                    .px(px(8.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(show(&held.keys)),
            )
            .children(list.into_iter().map(|(key, c)| {
                let can = self.is_available(c.id);
                press(c.id, self.command_title(c.id), theme)
                    .when(!can, |s| s.text_color(theme.ink3).aria_description("Not available"))
                    .h(px(28.))
                    .px(px(10.))
                    .gap(px(7.))
                    .rounded(px(10.))
                    .hover(|s| s)
                    .child(wash(theme.pick, 10.))
                    .child(
                        div()
                            .relative()
                            .when(can, |s| s.text_color(theme.gold_text))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(show(&key)),
                    )
                    .child(div().relative().child(self.command_title(c.id)))
                    .on_click(cx.listener(move |this, _, window, cx| this.run(c.id, window, cx)))
            }));
        Some(self.foot(0., p, bar, window).into_any_element())
    }

    /// The message, over the list of what the last action asks to be looked at.
    pub(crate) fn foot_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let toast = self.toast_view(window, cx);
        let up = if self.held.is_some() { 54. } else { 0. };
        let Some(card) = self.report_card(window, cx) else {
            let (p, text) = toast?;
            return Some(self.foot(up, p, text, window).into_any_element());
        };
        let since = self.report.as_ref()?.since;
        let toast = toast.map(|(p, text)| text.opacity(Easing::EaseOut.sample(p)));
        let both = div().flex().flex_col().items_center().gap(px(8.));
        let p = progress(since, 280, window, cx);
        Some(
            self.foot(up, p, both.children(toast).child(card), window)
                .into_any_element(),
        )
    }

    /// The message and how far it has come up.
    fn toast_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<(f32, Stateful<Div>)> {
        let toast = self.toast.as_ref()?;
        let mut p = progress(toast.at, 280, window, cx);
        if let Some(gone) = toast.gone {
            let out = progress(gone, 200, window, cx);
            if out >= 1. {
                self.toast = None;
                return None;
            }
            p = 1. - out;
        }
        let theme = &self.theme;
        let text = floating(theme, NOTE)
            .id("toast")
            .debug_selector(|| "toast".into())
            .role(Role::Status)
            .aria_label(toast.text.clone())
            .max_w(px(760.))
            .px(px(16.))
            .py(px(9.))
            .child(toast.text.clone());
        Some((p, text))
    }

    /// Puts something in the middle of the drawings, just above what is under them, rising as it comes.
    fn foot(&self, up: f32, p: f32, body: impl IntoElement, window: &Window) -> Div {
        let (stage, size) = (self.frame.stage, window.viewport_size());
        let panes = self.frame.panes.iter().filter(|r| r.w > 1.);
        let end = panes.map(|r| r.bottom()).fold(0., f32::max);
        let end = if end > 0. { end } else { stage.bottom() };
        let under = f32::from(size.height) - end + 12. + up;
        div()
            .absolute()
            .left(px(stage.x))
            .w(px(stage.w))
            .bottom(px(under - 10. * (1. - POP.sample(p))))
            .px(px(16.))
            .flex()
            .justify_center()
            .opacity(Easing::EaseOut.sample(p))
            .child(body)
    }
}
