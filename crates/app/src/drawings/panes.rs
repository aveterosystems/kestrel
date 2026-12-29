//! Which drawing fills which area, with the bar along its top.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use crate::{
    layout::Rect,
    widgets::place,
    workspace::{View, Workspace},
};

/// What an area for drawings holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PaneContent {
    Schematic,
    Board,
    Board3d,
}

impl Workspace {
    /// The contents of one drawing area, which fill it.
    ///
    /// This is the one place to put the canvases. An element here has to round its own corners by
    /// `self.corner_radius()`, as clipping is always to a plain rectangle.
    fn pane_content(&self, what: PaneContent, cx: &mut Context<Self>) -> AnyElement {
        if what == PaneContent::Board && self.in_footprint() {
            return self.footprint_view(cx);
        }
        if what == PaneContent::Board && self.in_symbol() {
            return self.symbol_view(cx);
        }
        let has_board = self.design.has_board || self.watched().is_some_and(|draft| draft.design.has_board);
        let text = match what {
            PaneContent::Board if has_board => return self.board_view(cx),
            PaneContent::Board => "No board in this design.",
            PaneContent::Schematic if !self.design.sheets.is_empty() => return self.sheet_view(cx),
            PaneContent::Schematic => "No schematic in this design.",
            PaneContent::Board3d if self.design.has_board => return self.board_3d_pane(cx),
            PaneContent::Board3d => "No board in this design.",
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .px(px(16.))
            .text_center()
            .text_color(self.theme.ink3)
            .child(text)
            .into_any_element()
    }

    pub(crate) fn panes_view(
        &mut self,
        panes: [Rect; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        self.sync_board_3d(cx);
        let twin = self.settings.layout.twin && self.view != View::Schematic;
        let what = [
            if twin {
                PaneContent::Board3d
            } else {
                PaneContent::Schematic
            },
            PaneContent::Board,
        ];
        let mut out = vec![];
        for (i, r) in panes.into_iter().enumerate() {
            if r.w > 1. && r.h > 1. {
                out.push(self.pane_view(i, what[i], r, window, cx));
            }
        }
        out
    }

    fn pane_view(
        &mut self,
        i: usize,
        what: PaneContent,
        rect: Rect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme.clone();
        let solid = self.board_3d.shown && self.board_3d.pane == i;
        let name = match what {
            PaneContent::Board if self.in_footprint() => "Footprint drawing",
            PaneContent::Board if self.in_symbol() => "Symbol drawing",
            PaneContent::Board if solid => "Board in 3D",
            PaneContent::Schematic => "Schematic drawing",
            PaneContent::Board => "Board drawing",
            PaneContent::Board3d => "Board in 3D",
        };
        let ring = theme.act;
        let corners = self.pane_corners(i);
        let drawing = self.pane_content(what, cx);
        place(rect)
            .id(("pane", i))
            .rounded_bl(corners.bottom_left)
            .rounded_br(corners.bottom_right)
            .overflow_hidden()
            .bg(theme.ground)
            .child(
                div()
                    .id("drawing")
                    .role(Role::Canvas)
                    .aria_label(name)
                    .track_focus(&self.panes_focus[i])
                    .tab_index(0)
                    .size_full()
                    .rounded_bl(corners.bottom_left)
                    .rounded_br(corners.bottom_right)
                    .border_2()
                    .border_color(gpui::transparent_black())
                    // Not after every shortcut, or it would flash round the drawing while someone works.
                    .when(self.by_tab, |s| s.focus_visible(move |s| s.border_color(ring)))
                    .on_any_mouse_down(cx.listener(move |this, _, window, cx| {
                        this.on_sheet = i == 0;
                        // Unless the click opened a box to type in.
                        if !window.default_prevented() {
                            this.panes_focus[i].focus(window, cx);
                        }
                        cx.notify();
                    }))
                    .child(drawing),
            )
            .children(
                self.results_scale()
                    .filter(|_| what == PaneContent::Board && self.view == View::Simulate),
            )
            .children(self.heads_up().filter(|_| what == PaneContent::Board && !solid))
            .when(self.board_3d.pane == i, |s| s.children(self.board_3d_tools(cx)))
            .child(self.drawing_bar(i, what, cx))
            .when(what == PaneContent::Schematic, |s| {
                s.children(self.find_text_bar(window, cx))
            })
            .into_any_element()
    }
}
