//! The window for how the board is made: its layers, and the rules its copper keeps to.
//!
//! - `stack`: the page of the layer stack; `classes`: that of net classes; `limits`: that of the limits of the board; `rules`: that of rule areas; `signals`: the page of signal checks;
//!   `testing`: the page of test point checks; `severity`: that of how bad each kind of finding is
//! - `grid`: the tables and notes on a page; `steps`: undo and redo while one is open

mod classes;
mod grid;
mod limits;
mod rules;
mod severity;
mod signals;
mod stack;
mod steps;
mod testing;
#[cfg(test)]
mod tests;

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use crate::{
    layout::Rect,
    overlays::{OverlayContent, room_for_window},
    panels::section::{list_line, scroller},
    widgets::{glide, plate},
    workspace::Workspace,
};
pub(crate) use classes::ClassesPage;
use grid::Page;
pub(crate) use limits::LimitsPage;
pub(crate) use severity::severities;
pub(crate) use signals::SignalsPage;
pub(crate) use stack::{StackPage, ratio_in_words};
pub(crate) use testing::TestingPage;

/// The pages, in the order they are listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SetupPage {
    #[default]
    Stack,
    Classes,
    Clearances,
    Areas,
    Pairs,
    Limits,
    Signals,
    Testing,
    Severity,
}

pub(crate) const PAGES: [(SetupPage, &str); 9] = [
    (SetupPage::Stack, "Layer stack"),
    (SetupPage::Classes, "Net classes"),
    (SetupPage::Clearances, "Clearances"),
    (SetupPage::Areas, "Rule areas"),
    (SetupPage::Pairs, "Length and pairs"),
    (SetupPage::Limits, "Board limits"),
    (SetupPage::Signals, "Signal checks"),
    (SetupPage::Testing, "Test points"),
    (SetupPage::Severity, "Check severity"),
];

impl Workspace {
    /// Opens the window on a page, or on the one it was last on.
    pub(crate) fn open_setup(&mut self, page: Option<SetupPage>, window: &mut Window, cx: &mut Context<Self>) {
        self.setup_page = page.unwrap_or(self.setup_page);
        self.open_overlay(OverlayContent::Setup, Rect::default(), window, cx);
    }

    pub(crate) fn setup_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (wide, high) = room_for_window(window);
        let (wide, high) = (wide.min(1180.), high.min(700.));
        let page = match self.setup_page {
            SetupPage::Stack => self.stack_view(window, cx),
            SetupPage::Classes => self.classes_view(window, cx),
            SetupPage::Limits => self.limits_view(window, cx),
            SetupPage::Signals => self.signals_view(window, cx),
            SetupPage::Testing => self.testing_view(window, cx),
            SetupPage::Severity => self.severity_view(cx),
            SetupPage::Clearances => self.clearances_view(window, cx),
            _ => self.rules_view(),
        };
        let whole = self
            .window_frame("setup", "Board setup", wide, cx)
            .h(px(high))
            .pb(px(0.))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .pt(px(6.))
                    .flex()
                    .child(self.setup_pages(cx))
                    .child(page.flex_1().h_full().min_w_0()),
            );
        div().child(whole)
    }

    fn rules_view(&mut self) -> Div {
        let scroll = self.scroll("setup");
        let page = div()
            .id("page")
            .overflow_x_scroll()
            .pl(px(16.))
            .pr(px(24.))
            .pb(px(16.))
            .children(self.rules_body());
        scroller("setupPage", &scroll, page)
    }

    /// The same grid as in the panel beside the board.
    fn clearances_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let scroll = self.scroll("setup");
        let page = div().pl(px(12.)).pr(px(24.)).pb(px(16.));
        let page = page.children(self.clearances(true, window, cx));
        scroller("setupPage", &scroll, page)
    }

    fn rules_body(&self) -> Vec<AnyElement> {
        let design = &self.design;
        let page = Page {
            theme: &self.theme,
            unit: self.unit(),
        };
        match self.setup_page {
            // They have views of their own, as they can be changed.
            SetupPage::Stack
            | SetupPage::Classes
            | SetupPage::Clearances
            | SetupPage::Limits
            | SetupPage::Signals
            | SetupPage::Testing
            | SetupPage::Severity => {
                vec![]
            }
            SetupPage::Areas => page.areas(&design.board),
            SetupPage::Pairs => vec![page.note("Length targets and pair matching aren't read from the design yet.")],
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
