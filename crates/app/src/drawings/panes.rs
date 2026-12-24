//! Which drawing fills which area, and the names and layer controls that float over them.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, ParentElement, Role, Stateful,
    Styled, div, prelude::*, px,
};

use crate::{
    drawings::shows::OtherLayers,
    layout::{Panel, Rect},
    overlays::{MenuLine, OverlayContent},
    widgets::{Seg, choice, chooser, opens, place, press, seg, swatch, tip, wash},
    workspace::{Drag, View, Workspace},
};

/// What an area for drawings holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PaneContent {
    Schematic,
    Board,
    Board3d,
    Signals,
}

impl Workspace {
    /// The contents of one drawing area, which fill it.
    ///
    /// This is the one place to put the canvases. An element here has to round its own corners by
    /// `self.corner_radius()`, as clipping is always to a plain rectangle.
    fn pane_content(&self, what: PaneContent, cx: &mut Context<Self>) -> AnyElement {
        let text = match what {
            PaneContent::Board if self.design.has_board => return self.board_view(cx),
            PaneContent::Board => "There is no board in this design.",
            PaneContent::Schematic if !self.design.sheets.is_empty() => return self.sheet_view(cx),
            PaneContent::Schematic => "There is no schematic in this design.",
            PaneContent::Board3d if self.design.has_board => return self.board_3d_pane(cx),
            PaneContent::Board3d => "There is no board in this design.",
            PaneContent::Signals => "Signal results appear here once the solver is connected.",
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
            if self.showing_signals() {
                PaneContent::Signals
            } else {
                PaneContent::Board
            },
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
        let split = self.view == View::Split;
        let solid = self.board_3d.shown && self.board_3d.pane == i;
        let name = match what {
            PaneContent::Board if solid => "Board in 3D",
            PaneContent::Schematic => "Schematic drawing",
            PaneContent::Board => "Board drawing",
            PaneContent::Board3d => "Board in 3D",
            PaneContent::Signals => "Signals",
        };
        let bar = i == 1
            && what != PaneContent::Signals
            && !solid
            && !self.settings.layout.is_seen(Panel::Layers)
            && self.view != View::Schematic;
        let ring = theme.act;
        let drawing = self.pane_content(what, cx);
        place(rect)
            .id(("pane", i))
            .rounded(px(self.corner_radius()))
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
                    .rounded(px(self.corner_radius()))
                    .border_2()
                    .border_color(gpui::transparent_black())
                    .focus_visible(move |s| s.border_color(ring))
                    .on_any_mouse_down(cx.listener(move |this, _, window, cx| {
                        this.on_sheet = i == 0;
                        this.panes_focus[i].focus(window, cx);
                        cx.notify();
                    }))
                    // The others have their own, as dragging with that button moves them.
                    .when(what == PaneContent::Signals, |s| {
                        s.on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, e: &MouseDownEvent, window, cx| {
                                this.canvas_menu(e.position.x.into(), e.position.y.into(), window, cx);
                            }),
                        )
                    })
                    .child(drawing),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(self.corner_radius()))
                    .shadow(theme.edge()),
            )
            .children(
                self.results_scale()
                    .filter(|_| what == PaneContent::Board && self.view == View::Simulate),
            )
            .when(split, |s| s.child(self.pane_name_view(i, what, cx)))
            .when(bar, |s| s.child(self.layer_bar(cx)))
            .when(self.board_3d.pane == i, |s| s.children(self.board_3d_tools(cx)))
            .into_any_element()
    }

    /// The name of a drawing, which can be carried to swap the two over.
    fn pane_name_view(&self, i: usize, what: PaneContent, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let twin = self.settings.layout.twin;
        let (name, about) = match (i, twin) {
            (1, _) => ("Board", "Drag to swap sides"),
            (_, true) => ("3D", "Drag to swap sides. Click to show the schematic here instead."),
            _ => (
                "Schematic",
                "Drag to swap sides. Click to show the board in 3D here instead.",
            ),
        };
        div()
            .id("chip")
            .absolute()
            .left(px(8.))
            .top(px(8.))
            .flex()
            .items_center()
            .rounded(px(9.))
            .bg(theme.float.opacity(0.88))
            .shadow(theme.edge())
            .occlude()
            .child(
                press("name", name, theme)
                    .h(px(26.))
                    .px(px(11.))
                    .rounded(px(9.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_grab()
                    .child(name)
                    .tooltip(tip(theme, about, String::new()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                            this.drag = Some(Drag::Pane {
                                second: i == 1,
                                from: e.position,
                                at: None,
                            });
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if i == 0 {
                            this.run(if twin { "vsplit" } else { "vtwin" }, window, cx);
                        }
                    })),
            )
            .when(
                what == PaneContent::Schematic && !self.design.schematic.instances.is_empty(),
                |s| {
                    let button = chooser("sheet", "Sheet", self.design.sheet_name(self.sheet).to_owned(), theme)
                        .h(px(26.))
                        .pr(px(6.))
                        .text_color(theme.ink2);
                    s.child(opens(button, cx, |this, at, window, cx| {
                        let list = this.design.facts.sheet_list.iter().map(|l| {
                            let k = l.at;
                            let item = MenuLine::new(this.design.sheet_name(k).to_owned(), move |this, _, cx| {
                                this.set_sheet(k, cx)
                            });
                            Some(item.on(k == this.sheet))
                        });
                        let list = list.collect();
                        this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
                    }))
                },
            )
    }

    /// The layer controls on the drawing, for when the Layers panel is out of the way.
    fn layer_bar(&self, cx: &mut Context<Self>) -> Div {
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
        let layers = design.facts.copper.iter().enumerate().map(|(i, l)| {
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
                div()
                    .id("layerbar")
                    .role(Role::Toolbar)
                    .aria_label("Layers")
                    .occlude()
                    .flex()
                    .items_center()
                    .gap(px(1.))
                    .h(px(36.))
                    .px(px(5.))
                    .max_w_full()
                    .overflow_x_scroll()
                    .rounded(px(10.))
                    .bg(theme.float.opacity(0.92))
                    .shadow(theme.lift())
                    .child(modes.mr(px(5.)))
                    .children(layers),
            )
    }
}
