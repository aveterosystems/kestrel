//! What floats over the 3D view: the bar of buttons, the cutting slider and the names of parts.

use ecad_model::{LayerId, Nm};
use ecad_render::three::{Axis, Cut};
use gpui::{AnyElement, App, Context, Div, IntoElement, ParentElement, Role, Stateful, Styled, div, prelude::*, px};

use crate::{
    overlays::Popover,
    widgets::{opens, quiet, slider, swatch, tip},
    workspace::Workspace,
};

impl Workspace {
    /// Cuts more or less of the board away, from the side that is nearer to the viewer.
    pub(super) fn cut_board_3d(&mut self, cut: f32, along: bool, cx: &mut Context<Self>) {
        (self.board_3d.options.cut, self.board_3d.options.along) = (cut, along);
        let axis = if along { Axis::Y } else { Axis::X };
        let eye = &self.board_3d.canvas.read(cx).drawer().eye;
        let i = usize::from(along);
        let (low, high) = (eye.volume.min[i], eye.volume.max[i]);
        let part = (high - low) * f64::from(cut);
        let at = if eye.goal().nearer(axis) < 0. {
            low + part
        } else {
            high - part
        };
        self.board_3d.options.at = (cut > 0.).then_some(Cut { axis, at: at as Nm });
        cx.notify();
    }

    /// The controls over the board in 3D.
    pub(crate) fn board_3d_tools(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let part = self.board_3d.canvas.read(cx).drawer().opacity();
        if part == 0. {
            return vec![];
        }
        let mut out = self.board_3d_tags(cx);
        out.push(self.board_3d_bar(cx).into_any_element());
        out.push(self.board_3d_cube(cx).into_any_element());
        vec![
            div()
                .absolute()
                .inset_0()
                .rounded(px(self.corner_radius()))
                .overflow_hidden()
                .opacity(part)
                .children(out)
                .into_any_element(),
        ]
    }

    fn board_3d_bar(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let narrow = self.sliding.drawn.panes[self.board_3d.pane].w < 560.;
        let bar = div()
            .id("solidbar")
            .role(Role::Toolbar)
            .aria_label("3D view")
            .occlude()
            .flex()
            .items_center()
            .gap(px(if narrow { 8. } else { 12. }))
            .h(px(38.))
            .pl(px(13.))
            .pr(px(5.))
            .max_w_full()
            .overflow_x_scroll()
            .rounded(px(10.))
            .bg(theme.float.opacity(0.92))
            .shadow(theme.lift())
            .text_color(theme.ink2)
            .whitespace_nowrap()
            .children(self.board_3d_sliders(narrow, cx))
            .child(self.board_3d_buttons(cx));
        div()
            .absolute()
            .left(px(8.))
            .right(px(8.))
            .bottom(px(12.))
            .flex()
            .justify_center()
            .child(bar)
    }

    fn board_3d_sliders(&self, narrow: bool, cx: &mut Context<Self>) -> [Div; 2] {
        let (theme, options) = (&self.theme, &self.board_3d.options);
        let row = |name: &'static str, slider: Stateful<Div>| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .child(name)
                .child(div().flex().w(px(if narrow { 52. } else { 92. })).child(slider))
        };
        let along = options.along;
        [
            row(
                "Separate",
                slider(
                    "spread",
                    "Separate the layers",
                    options.spread,
                    true,
                    theme,
                    cx,
                    |this, v, _, cx| {
                        this.board_3d.options.spread = v;
                        cx.notify();
                    },
                ),
            ),
            row(
                "Cut",
                slider(
                    "cut",
                    "Cut through the board",
                    options.cut,
                    true,
                    theme,
                    cx,
                    move |this, v, _, cx| {
                        this.cut_board_3d(v, along, cx);
                    },
                ),
            ),
        ]
    }

    fn board_3d_buttons(&self, cx: &mut Context<Self>) -> Div {
        let (theme, options) = (&self.theme, &self.board_3d.options);
        let missing = self.board_3d.canvas.read(cx).drawer().missing();
        let about = match missing {
            0 => "Show parts".to_owned(),
            1 => "Show parts. One 3D model could not be found, so a plain block stands for it.".to_owned(),
            n => format!("Show parts. {n} 3D models could not be found, so plain blocks stand for them."),
        };
        let button = |id: &'static str, name: &'static str, on: bool| quiet(id, name, on, theme).h(px(28.)).px(px(11.));
        let along = options.along;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .when(options.cut > 0., |s| {
                s.child(
                    button("way", if along { "Along" } else { "Across" }, false)
                        .tooltip(tip(theme, "Cut across the board, or along it", String::new()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cut_board_3d(this.board_3d.options.cut, !along, cx);
                        })),
                )
            })
            .child(
                button("flat", "Flat", options.flat)
                    .aria_selected(options.flat)
                    .tooltip(tip(
                        theme,
                        "Turn perspective off, for a true-scale view",
                        self.keys.text("ortho"),
                    ))
                    .on_click(cx.listener(|this, _, window, cx| this.run("ortho", window, cx))),
            )
            .child(
                button("parts", "Parts", options.parts)
                    .aria_selected(options.parts)
                    .tooltip(tip(theme, about, self.keys.text("bodies")))
                    .on_click(cx.listener(|this, _, window, cx| this.run("bodies", window, cx))),
            )
            .child(opens(button("view", "View", false), cx, |this, at, window, cx| {
                this.open_popover(Popover::View, Some(at), window, cx);
            }))
    }

    /// The name of each layer beside it, once the layers are far enough apart.
    fn board_3d_tags(&self, cx: &App) -> Vec<AnyElement> {
        let drawer = self.board_3d.canvas.read(cx).drawer();
        let (eye, theme) = (&drawer.eye, &self.theme);
        let Some(made) = drawer.loaded.here().filter(|_| drawer.look.spread > 0.12) else {
            return vec![];
        };
        let volume = &eye.volume;
        let corners = [0, 1, 2, 3].map(|k| [0, 1].map(|i| if k >> i & 1 == 0 { volume.min[i] } else { volume.max[i] }));
        let tag = |(i, layer): (usize, &LayerId)| {
            if !self.board_shows.seen.get(i).copied().unwrap_or(true) {
                return None;
            }
            let z = made.solid.scene.height_of(*layer, drawer.spread())?;
            let ends = corners
                .iter()
                .filter_map(|c| eye.camera.to_pixel([c[0], c[1], z], eye.size));
            let [x, y] = ends
                .min_by(|a, b| a[0].total_cmp(&b[0]))?
                .map(|v| (v / eye.ratio) as f32);
            let wide = eye.size[0] as f32 / eye.ratio as f32;
            let name = self.design.layer_name(*layer).to_owned();
            // Its right end is beside the layer, wherever its left end comes to.
            let right = (wide - x + 8.).min(wide - 90.);
            Some(
                div()
                    .absolute()
                    .right(px(right))
                    .top(px(y - 11.))
                    .h(px(21.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pl(px(7.))
                    .pr(px(9.))
                    .rounded(px(7.))
                    .bg(theme.float)
                    .text_size(px(12.))
                    .whitespace_nowrap()
                    .child(swatch(self.layer_colour(i)))
                    .child(name)
                    .into_any_element(),
            )
        };
        self.design.facts.copper.iter().enumerate().filter_map(tag).collect()
    }
}
