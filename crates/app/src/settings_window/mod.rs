//! The window for how the program looks and works, and for how the board is made. The first holds at once and is kept
//! on this computer. The pages of the board are in `board_setup`, as they are part of the design and can be undone.
//!
//! - `rows`: a setting on its line, with the way back to what it was; `group`: those that belong together, with a
//!   drawing that follows them; `side`: the names of the pages; `search`: finding a setting on any of them
//! - a file for each page: `general`, `appearance`, `layout`, `schematic`, `board`, `routing`, `pointing` and
//!   `shortcuts`. `nets` holds what the board's page has on how nets are drawn. That of the assistant is in
//!   `assistant::settings`

mod appearance;
mod board;
mod general;
mod group;
mod layout;
mod nets;
mod pointing;
mod routing;
mod rows;
mod schematic;
mod search;
mod shortcuts;
mod side;
#[cfg(test)]
mod tests;

use gpui::{AnyElement, Context, Div, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    layout::Rect,
    overlays::{OverlayContent, room_for_window},
    panels::section::scroller,
    workspace::Workspace,
};
pub(crate) use group::{Group, WIDE};
pub(crate) use rows::{Of, Row};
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
}

const PAGES: [(SettingsPage, &str); 9] = [
    (SettingsPage::General, "General"),
    (SettingsPage::Appearance, "Appearance"),
    (SettingsPage::Layout, "Window"),
    (SettingsPage::Schematic, "Schematic"),
    (SettingsPage::Board, "Board"),
    (SettingsPage::Routing, "Routing"),
    (SettingsPage::Pointing, "Mouse and trackpad"),
    (SettingsPage::Shortcuts, "Shortcuts"),
    (SettingsPage::Assistant, "Assistant"),
];

impl Workspace {
    /// Opens the window on a page of the program, or on the one it was last on.
    pub(crate) fn open_settings(&mut self, page: Option<SettingsPage>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_window_of_settings(window, cx);
        self.show_settings_page(page.unwrap_or(self.settings_page), cx);
    }

    pub(crate) fn open_window_of_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_settings("", window, cx);
        self.open_overlay(OverlayContent::Settings, Rect::default(), window, cx);
    }

    fn search_settings(&self, words: &str, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.inputs.settings.clone();
        input.update(cx, |input, cx| input.set_value(words.to_owned(), window, cx));
    }

    fn show_settings_page(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        self.settings_page = page;
        self.on_board_page = false;
        self.pointed_setting = None;
        self.finish_capture(cx);
        self.scroll("settings").set_offset(gpui::Point::default());
        if page == SettingsPage::Assistant {
            self.look_for_account_once(cx);
        }
        cx.notify();
    }

    pub(crate) fn settings_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (wide, high) = room_for_window(window);
        let (wide, high) = (wide.min(1180.), high.min(720.));
        // The board may have been closed since.
        self.on_board_page &= self.is_available("setup");
        let ask = self.settings_asked(cx);
        let page = match (&*ask, self.settings_page) {
            ("", _) if self.on_board_page => self.setup_view(window, cx),
            ("", SettingsPage::Shortcuts) => self.shortcuts_page(window, cx),
            ("", page) => {
                let groups = self.settings_groups(page, window, cx);
                self.setting_lines("settings", groups)
            }
            (ask, _) => {
                let found = self.settings_found(ask, window, cx);
                self.setting_lines("settings", found)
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
        }
    }

    /// A page made of groups. `scrolls` says which of the two kinds of pages it scrolls with.
    pub(crate) fn setting_lines(&mut self, scrolls: &'static str, groups: Vec<Group>) -> Div {
        let theme = self.theme.clone();
        let body: Vec<AnyElement> = match groups.is_empty() {
            true => vec![
                div()
                    .pt(px(6.))
                    .text_color(theme.ink3)
                    .child("No settings match.")
                    .into_any_element(),
            ],
            false => groups
                .into_iter()
                .enumerate()
                .map(|(i, group)| group.view(i == 0, &theme))
                .collect(),
        };
        let scroll = self.scroll(scrolls);
        let page = div().id("page").pl(px(24.)).pr(px(28.)).pb(px(24.));
        scroller(
            "settingsPage",
            &scroll,
            page.child(div().max_w(px(900.)).children(body)),
        )
    }
}
