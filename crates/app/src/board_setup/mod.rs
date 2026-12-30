//! How the board is made: its layers, and the rules its copper keeps to. These are pages of the window of settings.
//!
//! - `stack`: the page of the layer stack; `classes`: that of net classes; `limits`: that of the limits of the board;
//!   `rules`: that of rule areas; `signals`: that of signal checks; `testing`: that of test point checks; `severity`:
//!   that of how bad each kind of finding is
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

use gpui::{AnyElement, Context, Div, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{panels::section::scroller, workspace::Workspace};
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

impl SetupPage {
    /// What a page is found by, besides its name.
    pub(crate) fn words(self) -> &'static str {
        match self {
            Self::Stack => "stackup impedance copper core prepreg thickness material via span aspect ratio via-in-pad",
            Self::Classes => "clearance track width via size drill pair gap colour",
            Self::Clearances => "spacing between classes objects matrix grid",
            Self::Areas => "keepout",
            Self::Pairs => "differential skew uncoupled matching",
            Self::Limits => "minimum smallest clearance track width via annular ring hole edge manufacturer maker",
            Self::Signals => "plane gap return path crosstalk rise time",
            Self::Testing => "testpoint probe spacing",
            Self::Severity => "error warning ignore drc erc",
        }
    }
}

impl Workspace {
    /// Opens the window of settings on a page of the board, or on the one it was last on.
    pub(crate) fn open_setup(&mut self, page: Option<SetupPage>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_window_of_settings(window, cx);
        self.show_setup_page(page.unwrap_or(self.setup_page), cx);
    }

    pub(crate) fn show_setup_page(&mut self, page: SetupPage, cx: &mut Context<Self>) {
        self.finish_capture(cx);
        self.setup_page = page;
        self.on_board_page = true;
        self.pointed_setting = None;
        self.scroll("setup").set_offset(gpui::Point::default());
        cx.notify();
    }

    /// The page that is on show.
    pub(crate) fn setup_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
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
        page.debug_selector(|| "setup".into())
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
        let grid = div()
            .flex_1()
            .min_w(px(330.))
            .children(self.clearances(true, window, cx));
        let page = div().pl(px(25.)).pr(px(24.)).pt(px(8.)).pb(px(16.));
        let page = page.flex().flex_wrap().gap(px(16.));
        let page = page.children(self.drawn_clearance()).child(grid);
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
}
