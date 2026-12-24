//! The window for how the board is made: its layers, and the rules its copper keeps to.
//!
//! - `stack`: the page of layers; `rules`: the pages of design rules
//! - `grid`: the tables and notes on a page

mod grid;
mod rules;
mod stack;
#[cfg(test)]
mod tests;

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use crate::{
    layout::Rect,
    overlays::OverlayContent,
    panels::section::{list_line, scroller},
    widgets::{glide, plate},
    workspace::Workspace,
};
use grid::Page;

/// The pages, in the order they are listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SetupPage {
    #[default]
    Stack,
    Classes,
    BetweenClasses,
    Areas,
    Pairs,
    Limits,
}

const PAGES: [(SetupPage, &str); 6] = [
    (SetupPage::Stack, "Layer stack"),
    (SetupPage::Classes, "Net classes"),
    (SetupPage::BetweenClasses, "Between classes"),
    (SetupPage::Areas, "Rule areas"),
    (SetupPage::Pairs, "Length and pairs"),
    (SetupPage::Limits, "Board limits"),
];

impl Workspace {
    /// Opens the window on a page, or on the one it was last on.
    pub(crate) fn open_setup(&mut self, page: Option<SetupPage>, window: &mut Window, cx: &mut Context<Self>) {
        self.setup_page = page.unwrap_or(self.setup_page);
        self.open_overlay(OverlayContent::Setup, Rect::default(), window, cx);
    }

    pub(crate) fn setup_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let screen = window.viewport_size();
        let wide = 920_f32.min(f32::from(screen.width) - 32.);
        let high = 640_f32.min(f32::from(screen.height) - 40.);
        let theme = self.theme.clone();
        let page = self.setup_body();
        let scroll = self.scroll("setup");
        let page = div()
            .id("page")
            .overflow_x_scroll()
            .pl(px(16.))
            .pr(px(24.))
            .pb(px(16.))
            .children(page);
        let whole = div()
            .id("setup")
            .role(Role::Dialog)
            .aria_label("Board setup")
            .debug_selector(|| "setup".into())
            .w(px(wide))
            .h(px(high))
            .flex()
            .flex_col()
            .rounded(px(14.))
            .bg(theme.float)
            .shadow(theme.lift())
            .child(
                self.window_heading("Board setup", cx)
                    .flex_none()
                    .pl(px(24.))
                    .pr(px(16.))
                    .pt(px(16.))
                    .pb(px(10.)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.setup_pages(cx))
                    .child(scroller("setupPage", &scroll, page).h_full().min_w_0()),
            );
        div().child(whole)
    }

    fn setup_body(&self) -> Vec<AnyElement> {
        let design = &self.design;
        let page = Page {
            theme: &self.theme,
            unit: self.unit(),
        };
        match self.setup_page {
            SetupPage::Stack => page.stack(design, |layer| self.colour_of(layer)),
            SetupPage::Classes => page.classes(design),
            SetupPage::BetweenClasses => page.between_classes(&design.board.classes),
            SetupPage::Areas => page.areas(&design.board),
            SetupPage::Pairs => vec![page.note("Length targets and pair matching are not read from the design yet.")],
            SetupPage::Limits => page.limits(&design.board),
        }
    }

    /// The names of the pages, down the left.
    fn setup_pages(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let on = PAGES.iter().position(|page| page.0 == self.setup_page);
        glide("setupPages", on, plate(theme, theme.pick, 7., false))
            .role(Role::TabList)
            .aria_label("Pages")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(184.))
            .pl(px(15.))
            .pr(px(12.))
            .border_r_1()
            .border_color(theme.line)
            .children(PAGES.iter().enumerate().map(|(i, (page, name))| {
                let page = *page;
                list_line(i, *name, "", on == Some(i), self.row_height(), theme)
                    .role(Role::Tab)
                    .debug_selector(|| (*name).into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.setup_page = page;
                        this.scroll("setup").set_offset(gpui::Point::default());
                        cx.notify();
                    }))
            }))
    }
}
