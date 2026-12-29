//! The window for how the program looks and works, and the little of a project that isn't about its board. All of it
//! holds at once and is kept on this computer. How the board is made has a window of its own, `board_setup`, as that is
//! part of the design and can be undone.
//!
//! - `rows`: a setting on its line, with the way back to what it was; `search`: finding one on any page
//! - a file for each page: `general`, `appearance`, `layout`, `schematic`, `board`, `routing`, `pointing`, `shortcuts`
//!   and `project`. `nets` is the group of the board's page on how nets are drawn. That of the assistant is in `assistant::settings`

mod appearance;
mod board;
mod general;
mod layout;
mod nets;
mod pointing;
mod project;
mod routing;
mod rows;
mod schematic;
mod search;
mod shortcuts;
#[cfg(test)]
mod tests;

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use crate::{
    layout::Rect,
    overlays::{OverlayContent, room_for_window},
    panels::section::{list_line, scroller},
    widgets::{field, glide, plate},
    workspace::Workspace,
};
pub(crate) use rows::{Group, Of, Row};
pub(crate) use shortcuts::ShortcutCapture;

/// The pages, in the order they are listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    #[default]
    General,
    Appearance,
    Layout,
    Schematic,
    Board,
    Routing,
    Pointing,
    Shortcuts,
    Assistant,
    Project,
}

const PAGES: [(SettingsPage, &str); 10] = [
    (SettingsPage::General, "General"),
    (SettingsPage::Appearance, "Appearance"),
    (SettingsPage::Layout, "Window"),
    (SettingsPage::Schematic, "Schematic"),
    (SettingsPage::Board, "Board"),
    (SettingsPage::Routing, "Routing"),
    (SettingsPage::Pointing, "Mouse and trackpad"),
    (SettingsPage::Shortcuts, "Shortcuts"),
    (SettingsPage::Assistant, "Assistant"),
    (SettingsPage::Project, "This project"),
];

impl Workspace {
    /// Opens the window on a page, or on the one it was last on.
    pub(crate) fn open_settings(&mut self, page: Option<SettingsPage>, window: &mut Window, cx: &mut Context<Self>) {
        self.inputs
            .settings
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.open_overlay(OverlayContent::Settings, Rect::default(), window, cx);
        self.show_settings_page(page.unwrap_or(self.settings_page), cx);
    }

    fn show_settings_page(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        self.settings_page = page;
        self.finish_capture(cx);
        self.scroll("settings").set_offset(gpui::Point::default());
        if page == SettingsPage::Assistant {
            self.look_for_account_once(cx);
        }
        cx.notify();
    }

    pub(crate) fn settings_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (wide, high) = room_for_window(window);
        let (wide, high) = (wide.min(880.), high.min(660.));
        let ask = self.settings_asked(cx);
        let page = match (&*ask, self.settings_page) {
            ("", SettingsPage::Shortcuts) => self.shortcuts_page(window, cx),
            ("", page) => {
                let groups = self.settings_groups(page, window, cx);
                self.setting_lines(groups)
            }
            (ask, _) => {
                let found = self.settings_found(ask, window, cx);
                self.setting_lines(found)
            }
        };
        let whole = self
            .window_frame("settings", "Settings", wide, cx)
            .h(px(high))
            .pb(px(0.))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .pt(px(6.))
                    .flex()
                    .child(self.settings_side(ask.is_empty(), window, cx))
                    .child(page.flex_1().h_full().min_w_0()),
            );
        div().child(whole)
    }

    /// What a page holds. The shortcuts are a list of their own.
    fn settings_groups(&mut self, page: SettingsPage, window: &mut Window, cx: &mut Context<Self>) -> Vec<Group> {
        match page {
            SettingsPage::General => self.general_settings(cx),
            SettingsPage::Appearance => self.appearance_settings(cx),
            SettingsPage::Layout => self.layout_settings(window, cx),
            SettingsPage::Schematic => self.schematic_settings(cx),
            SettingsPage::Board => self.board_settings(cx),
            SettingsPage::Routing => self.routing_settings(cx),
            SettingsPage::Pointing => self.pointing_settings(cx),
            SettingsPage::Shortcuts => vec![],
            SettingsPage::Assistant => self.assistant_settings(cx),
            SettingsPage::Project => self.project_settings(cx),
        }
    }

    fn setting_lines(&mut self, groups: Vec<Group>) -> Div {
        let theme = self.theme.clone();
        let body: Vec<AnyElement> = match groups.is_empty() {
            true => vec![
                div()
                    .pt(px(6.))
                    .text_color(theme.ink3)
                    .child("No settings match.")
                    .into_any_element(),
            ],
            false => groups.into_iter().map(|group| group.view(&theme)).collect(),
        };
        let scroll = self.scroll("settings");
        let page = div().id("page").pl(px(20.)).pr(px(24.)).pb(px(20.));
        scroller(
            "settingsPage",
            &scroll,
            page.child(div().max_w(px(620.)).children(body)),
        )
    }

    /// The box to search in, and the names of the pages below it. None is marked while something is searched for.
    fn settings_side(&self, marks: bool, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let on = PAGES.iter().position(|page| marks && page.0 == self.settings_page);
        let pages = glide("settingsPages", on, plate(theme, theme.pick, 7., false))
            .role(Role::TabList)
            .aria_label("Pages")
            .flex()
            .flex_col()
            .children(PAGES.iter().enumerate().map(|(i, (page, name))| {
                let page = *page;
                list_line(i, *name, "", on == Some(i), self.row_height(), theme)
                    .role(Role::Tab)
                    .debug_selector(|| format!("settings {name}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let input = this.inputs.settings.clone();
                        input.update(cx, |input, cx| input.set_value("", window, cx));
                        this.show_settings_page(page, cx);
                    }))
            }));
        div()
            .flex_none()
            .w(px(196.))
            .pl(px(15.))
            .pr(px(12.))
            .border_r_1()
            .border_color(theme.line)
            .child(field(&self.inputs.settings, theme, window, cx).mb(px(8.)))
            .child(pages)
    }
}
