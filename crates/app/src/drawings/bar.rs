//! The bar along the top of each drawing: its name on the left, and on the right the buttons that act on that drawing
//! alone, always in the same order, so they stay in place from view to view.

use gpui::{
    Context, Div, FontWeight, MouseButton, MouseDownEvent, ParentElement, Stateful, Styled, div, prelude::*, px,
};

use crate::{
    drawings::panes::PaneContent,
    overlays::{MenuLine, OverlayContent},
    widgets::{Seg, choice, chooser, icon_button, icons, opens, press, seg, tip},
    workspace::{Drag, View, Workspace},
};

/// How tall everything on the bar is.
const HIGH: f32 = 29.;

impl Workspace {
    pub(super) fn drawing_bar(&self, i: usize, what: PaneContent, cx: &mut Context<Self>) -> Div {
        let board = i == 1 && self.design.has_board;
        div()
            .absolute()
            .top(px(8.))
            .left(px(8.))
            .right(px(8.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(self.drawing_name(i, what, cx))
            .child(div().flex_1())
            .when(board, |s| s.child(self.board_dimensions(cx)))
            .child(self.drawing_buttons(i, board, cx))
    }

    /// The name of a drawing. Beside another it can be carried to swap the two over.
    fn drawing_name(&self, i: usize, what: PaneContent, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let split = self.view == View::Split;
        let twin = self.settings.layout.twin;
        let (name, about) = match what {
            PaneContent::Board => ("Board", "Drag to swap sides"),
            PaneContent::Board3d => ("3D", "Drag to swap sides. Click to show the schematic here instead."),
            PaneContent::Schematic => (
                "Schematic",
                "Drag to swap sides. Click to show the board in 3D here instead.",
            ),
        };
        let label = press("name", name, theme)
            .h(px(HIGH))
            .px(px(11.))
            .rounded(px(9.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(name)
            .when(split, |s| {
                s.cursor_grab()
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
                    }))
            });
        self.on_drawing(div().id("chip")).child(label).when(
            what == PaneContent::Schematic && !self.design.schematic.instances.is_empty(),
            |s| s.child(self.sheet_chooser(cx)),
        )
    }

    fn sheet_chooser(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let button = chooser("sheet", "Sheet", self.design.sheet_name(self.sheet).to_owned(), theme)
            .h(px(HIGH))
            .pr(px(8.))
            .text_color(theme.ink2);
        opens(button, cx, |this, at, window, cx| {
            let list = this.design.facts.sheet_list.iter().map(|l| {
                let k = l.at;
                let item = MenuLine::new(this.design.sheet_name(k).to_owned(), move |this, _, cx| {
                    this.set_sheet(k, cx)
                });
                Some(item.on(k == this.sheet))
            });
            let list = list.collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        })
    }

    /// Whether the board is drawn flat or in 3D.
    fn board_dimensions(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let keys = [self.keys.text("d2"), self.keys.text("d3")];
        let list = ["2D", "3D"].into_iter().zip(keys).map(|(n, k)| {
            let mut c = choice(n);
            c.tip = Some((format!("Show the board in {n}").into(), k));
            c
        });
        let on = Some(usize::from(self.split_in_3d));
        seg(
            "dims",
            Seg::Plain,
            list.collect(),
            on,
            theme,
            cx,
            |this, i, window, cx| this.run(["d2", "d3"][i], window, cx),
        )
        .aria_label("Board view")
        .rounded(px(9.))
        .bg(theme.float.opacity(0.88))
        .shadow(theme.edge())
        .occlude()
    }

    /// Flipping the board over, and fitting the drawing to its area.
    fn drawing_buttons(&self, i: usize, board: bool, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let button = |id: &'static str, name: &'static str, body: &'static str| {
            icon_button((id, i), name, body, true, theme)
                .debug_selector(move || format!("{id} {i}"))
                .tooltip(tip(theme, name, self.keys.text(id)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    // The button acts on its own drawing, not on the one last clicked.
                    this.on_sheet = i == 0;
                    this.run(id, window, cx);
                }))
        };
        self.on_drawing(div())
            .px(px(2.5))
            .gap(px(1.))
            .when(board, |s| s.child(button("flip", "Flip board", icons::FLIP)))
            .child(button("fit", "Fit to view", icons::FIT))
    }

    /// The look of everything on the bar: a small surface over the drawing.
    fn on_drawing<E: Styled + InteractiveElement>(&self, e: E) -> E {
        let theme = &self.theme;
        e.flex()
            .flex_none()
            .items_center()
            .h(px(HIGH))
            .rounded(px(9.))
            .bg(theme.float.opacity(0.88))
            .shadow(theme.edge())
            .occlude()
    }
}
