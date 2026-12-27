//! Giving the window new colours.

use gpui::{Context, Window, WindowAppearance};

use crate::{
    theme::{Mode, Theme},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn restyle(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut crate::theme::Looks)) {
        change(&mut self.settings.looks);
        self.theme = Theme::new(&self.settings.looks);
        self.style_text_boxes(cx);
        self.save_settings_soon(cx);
        cx.notify();
    }

    /// Has the window be dark or light as the system is, from now on or not any more.
    pub(crate) fn follow_system_mode(&mut self, follows: bool, window: &Window, cx: &mut Context<Self>) {
        self.restyle(cx, |looks| looks.follows_system = follows);
        self.system_mode_changed(window, cx);
    }

    /// The system is dark or light now.
    pub(crate) fn system_mode_changed(&mut self, window: &Window, cx: &mut Context<Self>) {
        let mode = match window.appearance() {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Mode::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => Mode::Light,
        };
        let looks = &self.settings.looks;
        if looks.follows_system && looks.mode != mode {
            self.restyle(cx, |looks| looks.mode = mode);
        }
    }

    /// Chooses one of them, whatever the system is.
    pub(crate) fn set_mode_of_window(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.restyle(cx, |looks| {
            looks.mode = mode;
            looks.follows_system = false;
        });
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
