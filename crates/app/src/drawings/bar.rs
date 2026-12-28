//! The bar along the top of each drawing: its name on the left, and on the right the buttons that act on that drawing
//! alone, always in the same order, so they stay in place from view to view.

use gpui::{
    Context, Div, FontWeight, MouseButton, MouseDownEvent, ParentElement, Stateful, Styled, div, prelude::*, px,
};

use crate::{
    drawings::panes::PaneContent,
    overlays::{OverlayContent, Popover},
    widgets::{Seg, choice, icon_button, icons, opens, press, seg, tip},
    workspace::{Drag, View, Workspace},
};

/// How tall everything on the bar is.
const HIGH: f32 = 29.;

impl Workspace {
    pub(super) fn drawing_bar(&self, i: usize, what: PaneContent, cx: &mut Context<Self>) -> Div {
        let board = i == 1 && self.design.has_board && !self.in_library_editor();
        div()
            .absolute()
            .top(px(8.))
            .left(px(8.))
            .right(px(8.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(self.drawing_name(i, what, cx))
            .children(
                self.proposal_switch(what != PaneContent::Schematic, cx)
                    .filter(|_| !self.in_library_editor()),
            )
            .child(div().flex_1())
            .when(board || self.in_footprint(), |s| s.child(self.board_dimensions(cx)))
            .child(self.drawing_buttons(i, board, cx))
    }

    /// The name of a drawing. Beside another it can be carried to swap the two over.
    fn drawing_name(&self, i: usize, what: PaneContent, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let split = self.view == View::Split;
        let twin = self.settings.layout.twin;
        let (name, about) = match what {
            PaneContent::Board if self.in_footprint() => ("Footprint", ""),
            PaneContent::Board if self.in_symbol() => ("Symbol", ""),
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
        self.on_drawing(div().id("chip")).child(label)
    }

    /// Whether the board or the footprint is drawn flat or in 3D.
    fn board_dimensions(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let what = if self.in_footprint() { "footprint" } else { "board" };
        let keys = [self.keys.text("d2"), self.keys.text("d3")];
        let list = ["2D", "3D"].into_iter().zip(keys).map(|(n, k)| {
            let mut c = choice(n);
            c.tip = Some((format!("Show the {what} in {n}").into(), k));
            c
        });
        let on = Some(usize::from(self.is_in_3d()));
        seg(
            "dims",
            Seg::Plain,
            list.collect(),
            on,
            theme,
            cx,
            |this, i, window, cx| this.run(["d2", "d3"][i], window, cx),
        )
        .aria_label("Flat or 3D")
        .rounded(px(9.))
        .bg(theme.float.opacity(0.88))
        .shadow(theme.edge())
        .occlude()
    }

    /// What the board shows, flipping it over, and fitting the drawing to its area.
    fn drawing_buttons(&self, i: usize, board: bool, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let shows = board.then(|| self.board_view_button(cx));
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
            .children(shows)
            .when(board, |s| s.child(button("flip", "Flip board", icons::FLIP)))
            .child(button("fit", "Fit to view", icons::FIT))
    }

    /// Opens the choice of what the board shows, which stays lit while that is open.
    fn board_view_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (theme, name) = (&self.theme, "Board display options");
        let is_open = self
            .overlay
            .as_ref()
            .is_some_and(|open| open.closing.is_none() && matches!(open.what, OverlayContent::Popover(Popover::View)));
        let button = icon_button("view", name, icons::EYE, true, theme)
            .debug_selector(|| "view".into())
            .when(is_open, |s| s.bg(theme.raised).text_color(theme.ink))
            .tooltip(tip(theme, name, self.keys.text("viewopts")));
        opens(button, cx, |this, at, window, cx| {
            this.open_popover(Popover::View, Some(at), window, cx);
        })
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

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, size};

    use super::*;
    use crate::{example, widgets::Pressed, workspace::tests::open};

    #[gpui::test]
    fn what_the_board_shows_is_chosen_from_its_own_bar(cx: &mut TestAppContext) {
        let (view, cx) = open(example::design(), cx);
        cx.update(|_, cx| cx.set_reduce_motion(true));
        for command in ["vboard", "d3", "vsplit", "vtwin"] {
            // The smallest window as well, where two drawings leave the least room.
            for wide in [1480., 900.] {
                cx.simulate_resize(size(px(wide), px(560.)));
                view.update_in(cx, |this, window, cx| this.run(command, window, cx));
                cx.run_until_parked();
                let [eye, flip, fit] =
                    ["view", "flip 1", "fit 1"].map(|name| cx.debug_bounds(name).expect("it is on the bar"));
                assert!(
                    eye.right() <= flip.left() && flip.right() <= fit.left(),
                    "{command} {wide}"
                );
                cx.simulate_click(eye.center(), Modifiers::default());
                cx.run_until_parked();
                // A tooltip still on its way would lie on the list.
                assert_eq!(cx.update(|_, cx| cx.global::<Pressed>().0), eye.center());
                let list = cx.debug_bounds("pop").expect("its list opens");
                assert!(
                    list.top() >= eye.bottom(),
                    "{command} {wide}: {list:?} leaves {eye:?} in sight"
                );
                view.update_in(cx, |this, window, cx| {
                    let open = this.overlay.as_ref().filter(|open| open.closing.is_none());
                    let is_open = open.is_some_and(|o| matches!(o.what, OverlayContent::Popover(Popover::View)));
                    assert!(is_open, "{command} {wide}: {eye:?}");
                    this.close_overlays(window, cx);
                });
            }
        }
        view.update_in(cx, |this, window, cx| this.run("vsch", window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("view").is_none(), "a sheet has nothing of the kind");
    }
}
