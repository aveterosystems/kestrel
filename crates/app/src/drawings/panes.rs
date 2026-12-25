//! Which drawing fills which area, and the names and layer controls that float over them.

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Role, Stateful, Styled, div, prelude::*, px};

use crate::{
    drawings::shows::OtherLayers,
    layout::{Panel, Rect},
    overlays::Popover,
    widgets::{Seg, choice, floating_bar, opens, place, press, quiet, seg, swatch, tip, wash},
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
        // With two areas it is in the one for the board.
        if self.has_nothing_open() && (what == PaneContent::Board || self.view == View::Schematic) {
            return self.start_view(cx);
        }
        let text = match what {
            PaneContent::Board if self.design.has_board => return self.board_view(cx),
            PaneContent::Board => "There is no board in this design.",
            PaneContent::Schematic if !self.design.sheets.is_empty() => return self.sheet_view(cx),
            PaneContent::Schematic => "There is no schematic in this design.",
            PaneContent::Board3d if self.design.has_board => return self.board_3d_pane(cx),
            PaneContent::Board3d => "There is no board in this design.",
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

    pub(crate) fn panes_view(&mut self, panes: [Rect; 2], cx: &mut Context<Self>) -> Vec<AnyElement> {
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
                out.push(self.pane_view(i, what[i], r, cx));
            }
        }
        out
    }

    fn pane_view(&mut self, i: usize, what: PaneContent, rect: Rect, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let solid = self.board_3d.shown && self.board_3d.pane == i;
        let name = match what {
            PaneContent::Board if solid => "Board in 3D",
            PaneContent::Schematic => "Schematic drawing",
            PaneContent::Board => "Board drawing",
            PaneContent::Board3d => "Board in 3D",
        };
        let bar = i == 1 && !solid && self.view != View::Schematic && self.design.has_board;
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
            .when(bar, |s| s.child(self.layer_bar(cx)))
            .when(self.board_3d.pane == i, |s| s.children(self.board_3d_tools(cx)))
            .when(!self.has_nothing_open(), |s| s.child(self.drawing_bar(i, what, cx)))
            .into_any_element()
    }

    /// What the board shows, on the board itself, with a button for each layer when the Layers panel is out of the
    /// way.
    fn layer_bar(&self, cx: &mut Context<Self>) -> Div {
        let with_layers = !self.settings.layout.is_seen(Panel::Layers);
        let theme = &self.theme;
        let design = &self.design;
        let others = [OtherLayers::Show, OtherLayers::Dim, OtherLayers::Hide];
        let on = others.iter().position(|o| *o == self.board_shows.others);
        let modes = seg(
            "others",
            Seg::Plain,
            ["All", "Dim", "Only"].map(choice).into(),
            on,
            theme,
            cx,
            move |this, i, _, cx| {
                this.board_shows.others = others[i];
                cx.notify();
            },
        );
        let layers = design
            .facts
            .copper
            .iter()
            .enumerate()
            .filter(|_| with_layers)
            .map(|(i, l)| {
                let on = i == self.board_shows.layer;
                let seen = self.board_shows.seen.get(i).copied().unwrap_or(true);
                let name = design.layer_name(*l).to_owned();
                press(("layer", i), name.clone(), theme)
                    .aria_selected(on)
                    .h(px(26.))
                    .px(px(9.))
                    .gap(px(6.))
                    .rounded(px(6.))
                    .text_color(if on { theme.ink } else { theme.ink2 })
                    .hover(|s| s)
                    .when(on, |s| s.bg(theme.thumb))
                    .when(!on, |s| s.child(wash(theme.raised, 6.)))
                    .when(!seen, |s| s.opacity(0.45))
                    .child(swatch(self.layer_colour(i)))
                    .child(div().relative().child(name))
                    .tooltip(tip(theme, design.facts.role[i].clone(), String::new()))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_layer(i, cx)))
            });
        div()
            .absolute()
            .left(px(8.))
            .right(px(8.))
            .bottom(px(12.))
            .flex()
            .justify_center()
            .child(
                floating_bar("layerbar", "Layers", theme)
                    .gap(px(1.))
                    .px(px(5.))
                    .child(modes.mr(px(5.)))
                    .children(layers)
                    .child(self.board_view_button(cx)),
            )
    }

    /// Opens the choice of what the board shows.
    fn board_view_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let view =
            quiet("view", "View", false, theme).tooltip(tip(theme, "What the board shows", self.keys.text("viewopts")));
        opens(view, cx, |this, at, window, cx| {
            this.open_popover(Popover::View, Some(at), window, cx);
        })
    }
}
