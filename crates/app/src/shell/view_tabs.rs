//! The views as tabs at the top of the window. The open one runs into the panel of the drawing below it.

use gpui::{
    Bounds, Context, FontWeight, IntoElement, MouseButton, ParentElement, PathBuilder, Pixels, Role, Styled, Window,
    div, point, prelude::*, px,
};

use crate::{
    layout::{Rect, arrange::TITLE},
    theme::Theme,
    widgets::{glide, plate, press, wash},
    workspace::{View, Workspace},
};

/// The views, of which the editors' are only there while something is open in them.
const VIEWS: [(View, &str); 6] = [
    (View::Schematic, "Schematic"),
    (View::Split, "Split"),
    (View::Board, "Board"),
    (View::Simulate, "Simulate"),
    (View::Footprint, "Footprint"),
    (View::Symbol, "Symbol"),
];

/// How far the tabs stay below the top of the window.
const ABOVE: f32 = 5.;

impl Workspace {
    /// How far from the left of the window the first tab can start and still run into the drawing's panel: clear of
    /// the round corner of the panel, and of the curve at the foot of the tab.
    pub(super) fn first_tab_from(&self) -> f32 {
        self.sliding.drawn.bar.x + 2. * self.corner_radius()
    }

    /// The tabs, closer together where the menus leave little room.
    pub(super) fn view_tabs(&self, close: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let open: Vec<_> = VIEWS
            .into_iter()
            .filter(|(view, _)| match view {
                View::Footprint => self.footprint.open.is_some(),
                View::Symbol => self.symbol.open.is_some(),
                _ => true,
            })
            .collect();
        let on = open.iter().position(|(view, _)| *view == self.view);
        glide(
            "views",
            on,
            open_tab(theme, self.sliding.drawn.bar, self.corner_radius()),
        )
        .debug_selector(|| "views".into())
        .role(Role::TabList)
        .aria_label("Views")
        .flex()
        .flex_none()
        .h(px(TITLE - ABOVE))
        .mt(px(ABOVE))
        // Or the press would start moving the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(open.into_iter().map(|(view, name)| {
            let (me, over) = (view == self.view, theme.ink);
            press(name, name, theme)
                .debug_selector(|| name.into())
                .role(Role::Tab)
                .aria_selected(me)
                .h_full()
                .px(px(if close { 8. } else { 15. }))
                // In line with the buttons of the window.
                .pb(px(ABOVE))
                .rounded(px(self.corner_radius()))
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(13.))
                .text_color(if me { theme.ink } else { theme.ink3 })
                .hover(move |s| s.text_color(over))
                .on_click(cx.listener(move |this, _, _, cx| this.set_view(view, cx)))
                .when(!me, |s| {
                    s.child(
                        div()
                            .absolute()
                            .left(px(3.))
                            .right(px(3.))
                            .top(px(3.))
                            .bottom(px(3. + ABOVE))
                            .child(wash(theme.ink.opacity(0.06), 7.)),
                    )
                })
                .child(div().relative().child(name))
        }))
    }
}

/// Draws the open tab as one shape with the `panel` below it. Where a side panel leaves no room for that, it is a
/// plate of its own.
fn open_tab(theme: &Theme, panel: Rect, radius: f32) -> impl Fn(Bounds<Pixels>, &mut Window) + 'static {
    let (ground, line) = (theme.panel, theme.line);
    let alone = plate(theme, theme.thumb, 7., true);
    move |tab, window| {
        let (left, right) = (f32::from(tab.left()), f32::from(tab.right()));
        if !runs_into(panel, left, right, radius) {
            let mut inner = tab;
            inner.origin.y += px(3.);
            inner.size.height -= px(6. + ABOVE);
            return alone(inner, window);
        }
        let mut shape = tab_line(
            PathBuilder::fill(),
            (left, right),
            f32::from(tab.top()),
            panel.y,
            radius,
        );
        // Down over the edge of the panel, so no line is left between the two.
        shape.line_to(point(px(right + radius), px(panel.y + 1.)));
        shape.line_to(point(px(left - radius), px(panel.y + 1.)));
        shape.close();
        let edge = tab_line(
            PathBuilder::stroke(px(1.)),
            (left, right),
            f32::from(tab.top()),
            panel.y,
            radius,
        );
        for (path, colour) in [(shape, ground), (edge, line)] {
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        }
    }
}

/// Whether a tab with its curves stands on the straight part of the top of `panel`.
fn runs_into(panel: Rect, left: f32, right: f32, radius: f32) -> bool {
    // The highlight swings a little past a tab as it settles.
    let slack = 6.;
    left - 2. * radius + slack >= panel.x && right + 2. * radius - slack <= panel.right()
}

/// The line round a tab: out of the top edge of the panel, over the tab and into the edge again.
fn tab_line(mut path: PathBuilder, (left, right): (f32, f32), top: f32, panel: f32, radius: f32) -> PathBuilder {
    // The middle of a line one point wide.
    let (left, right, top, foot) = (left + 0.5, right - 0.5, top + 0.5, panel + 0.5);
    let at = |x: f32, y: f32| point(px(x), px(y));
    let bend = |path: &mut PathBuilder, clockwise, to| path.arc_to(at(radius, radius), px(0.), false, clockwise, to);
    path.move_to(at(left - radius, foot));
    bend(&mut path, false, at(left, foot - radius));
    path.line_to(at(left, top + radius));
    bend(&mut path, true, at(left + radius, top));
    path.line_to(at(right - radius, top));
    bend(&mut path, true, at(right, top + radius));
    path.line_to(at(right, foot - radius));
    bend(&mut path, false, at(right + radius, foot));
    path
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, px};

    use super::runs_into;
    use crate::{
        example,
        layout::{Rect, built_in},
        workspace::tests::open,
    };

    #[test]
    fn a_tab_only_runs_into_a_panel_it_stands_on() {
        let panel = Rect::new(200., 42., 400., 36.);
        assert!(runs_into(panel, 220., 300., 10.));
        assert!(runs_into(panel, 500., 580., 10.));
        // Over the corner, half past the end, and over the panel beside it.
        assert!(!runs_into(panel, 205., 300., 10.));
        assert!(!runs_into(panel, 550., 630., 10.));
        assert!(!runs_into(panel, 700., 780., 10.));
    }

    /// Side panels on the left push the tabs along, so that the first still runs into the drawing.
    #[gpui::test]
    fn the_first_tab_stands_on_the_drawing(cx: &mut TestAppContext) {
        let (view, cx) = open(example::design(), cx);
        cx.update(|_, cx| cx.set_reduce_motion(true));
        // Menus in the window start the tabs further along.
        view.update(cx, |this, _| {
            this.own_menus = false;
            this.settings.layout = built_in("Two sides");
        });
        for wide in [900., 1480.] {
            cx.simulate_resize(gpui::size(px(wide), px(873.)));
            let mut starts = vec![];
            for _ in 0..2 {
                view.update_in(cx, |this, window, cx| this.run("sideleft", window, cx));
                cx.run_until_parked();
                let tab = cx.debug_bounds("Schematic").expect("the first tab");
                let (bar, radius) = view.read_with(cx, |this, _| (this.frame.bar, this.corner_radius()));
                assert!(
                    runs_into(bar, tab.left().into(), tab.right().into(), radius),
                    "{wide}: {tab:?}, {bar:?}"
                );
                starts.push(tab.left());
            }
            assert_ne!(starts[0], starts[1], "the left side did not move the tabs");
        }
    }

    /// The tabs give way over the side panel before the search leaves the window.
    #[gpui::test]
    fn a_wide_left_side_leaves_the_search_in_reach(cx: &mut TestAppContext) {
        let (view, cx) = open(example::design(), cx);
        cx.update(|_, cx| cx.set_reduce_motion(true));
        for editor in ["newfp", "newsym"] {
            view.update_in(cx, |this, window, cx| this.run(editor, window, cx));
            cx.run_until_parked();
        }
        view.update(cx, |this, _| {
            this.own_menus = false;
            this.settings.layout = built_in("Two sides");
            this.settings.layout.size[0] = 460.;
            this.settings.layout.off[1] = true;
        });
        for wide in [900., 1161., 1480.] {
            cx.simulate_resize(gpui::size(px(wide), px(560.)));
            cx.run_until_parked();
            let views = cx.debug_bounds("views").expect("the views");
            let find = cx.debug_bounds("find").expect("the search");
            assert!(
                views.right() <= find.left() && find.right() <= px(wide),
                "{wide}: {views:?}, {find:?}"
            );
        }
    }
}
