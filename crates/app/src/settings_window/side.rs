//! The names of all pages down the left of the window, under a box to search in.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use super::PAGES;
use crate::{
    board_setup,
    panels::section::list_line,
    widgets::{field, glide, plate},
    workspace::Workspace,
};

impl Workspace {
    /// No page is marked while something is searched for.
    pub(super) fn settings_side(&self, marks: bool, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let has_board = self.is_available("setup");
        let title = |name| {
            let title = div().px(px(9.)).pt(px(8.)).pb(px(3.)).text_size(px(11.5));
            title.text_color(self.theme.ink3).child(name)
        };
        let pages = div()
            .id("pages")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pb(px(12.))
            .child(title("This computer"))
            .child(self.pages_of_program(marks && !self.on_board_page, cx))
            .when(has_board, |s| {
                s.child(title("This board"))
                    .child(self.pages_of_board(marks && self.on_board_page, cx))
            });
        div()
            .flex_none()
            .w(px(184.))
            .h_full()
            .pl(px(15.))
            .pr(px(12.))
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(self.theme.line)
            .child(field(&self.inputs.settings, &self.theme, window, cx).flex_none())
            .child(pages)
            .into_any_element()
    }

    fn pages_of_program(&self, marks: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let on = PAGES.iter().position(|page| marks && page.0 == self.settings_page);
        let line = |(i, (page, name)): (usize, &(super::SettingsPage, &'static str))| {
            let page = *page;
            list_line(i, *name, "", on == Some(i), self.row_height(), theme)
                .role(Role::Tab)
                .debug_selector(|| format!("settings {name}"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.search_settings("", window, cx);
                    this.show_settings_page(page, cx);
                }))
        };
        let lines: Vec<_> = PAGES.iter().enumerate().map(line).collect();
        glide("settingsPages", on, plate(theme, theme.pick, 7., false))
            .role(Role::TabList)
            .aria_label("This computer")
            .flex()
            .flex_col()
            .children(lines)
            .into_any_element()
    }

    fn pages_of_board(&self, marks: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let pages = &board_setup::PAGES;
        let on = pages.iter().position(|page| marks && page.0 == self.setup_page);
        let line = |(i, (page, name)): (usize, &(board_setup::SetupPage, &'static str))| {
            let page = *page;
            list_line(i, *name, "", on == Some(i), self.row_height(), theme)
                .role(Role::Tab)
                .debug_selector(|| (*name).into())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.search_settings("", window, cx);
                    this.show_setup_page(page, cx);
                }))
        };
        let lines: Vec<_> = pages.iter().enumerate().map(line).collect();
        glide("setupPages", on, plate(theme, theme.pick, 7., false))
            .role(Role::TabList)
            .aria_label("This board")
            .flex()
            .flex_col()
            .children(lines)
            .into_any_element()
    }
}
