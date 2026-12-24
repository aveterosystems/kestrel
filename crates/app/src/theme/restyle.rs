//! Giving the window new colours.

use gpui::Context;

use crate::{theme::Theme, workspace::Workspace};

impl Workspace {
    pub(crate) fn restyle(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut crate::theme::Looks)) {
        change(&mut self.settings.looks);
        self.theme = Theme::new(&self.settings.looks);
        self.style_text_boxes(cx);
        self.save_settings_soon(cx);
        cx.notify();
    }

    /// Gives the text boxes and scroll bars our colours.
    pub(crate) fn style_text_boxes(&self, cx: &mut Context<Self>) {
        let t = &self.theme;
        let theme = gpui_base::Theme::global_mut(cx);
        theme.appearance = if t.dark {
            gpui_base::ThemeAppearance::Dark
        } else {
            gpui_base::ThemeAppearance::Light
        };
        let c = &mut theme.tokens.colors;
        c.background = t.panel;
        c.foreground = t.ink;
        c.muted_foreground = t.ink3;
        c.border = t.line;
        c.input = t.line;
        c.primary = t.ink;
        c.accent = t.raised;
        c.ring = t.act;
        c.selection = t.act.opacity(0.32);
        let (clear, thumb) = (gpui::transparent_black(), t.ink3);
        theme.scrollbar = gpui_base::ScrollbarTheme::new().with_styles(
            gpui_base::ScrollbarStyles::default()
                .track(|s| s.bg(clear).border_color(clear))
                .track_hover(|s| s.bg(clear).border_color(clear))
                .track_active(|s| s.bg(clear).border_color(clear))
                .thumb(|s| s.bg(thumb.opacity(0.45)))
                .thumb_hover(|s| s.bg(thumb.opacity(0.7)))
                .thumb_active(|s| s.bg(thumb.opacity(0.8))),
        );
    }
}
