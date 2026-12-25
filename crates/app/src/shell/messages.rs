//! What the app says near the foot of the window: a short message, and the keys that can follow the first of a pair.

use std::time::Instant;

use gpui::{
    AnyElement, ClipboardItem, Context, Div, FontWeight, IntoElement, ParentElement, Role, SharedString, Styled, Task,
    Window, div, prelude::*, px,
};
use gpui_base::motion::Easing;

use crate::{
    keys::show,
    widgets::{NOTE, POP, floating, ms, press, progress, wash},
    workspace::Workspace,
};

/// A message near the foot of the window.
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
            .role(Role::Status)
            .aria_label("Keys that can follow")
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
        Some(foot(46., p, bar).into_any_element())
    }

    pub(crate) fn toast_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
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
        let up = if self.held.is_some() { 100. } else { 62. };
        let text = floating(theme, NOTE)
            .id("toast")
            .role(Role::Status)
            .aria_label(toast.text.clone())
            .px(px(16.))
            .py(px(9.))
            .child(toast.text.clone());
        Some(foot(up, p, text).into_any_element())
    }
}

/// Puts something in the middle near the foot of the window, rising as it comes.
fn foot(up: f32, p: f32, body: impl IntoElement) -> Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(up - 10. * (1. - POP.sample(p))))
        .px(px(16.))
        .flex()
        .justify_center()
        .opacity(Easing::EaseOut.sample(p))
        .child(body)
}
