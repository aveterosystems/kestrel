//! What floats over the 3D view: the cube to turn it and the names of layers. Its settings are in the board's View menu.

use ecad_model::{LayerId, Nm};
use ecad_render::three::{Axis, Cut};
use gpui::{AnyElement, App, Context, Div, IntoElement, ParentElement, Styled, div, px};

use crate::{theme::Theme, widgets::swatch, workspace::Workspace};

impl Workspace {
    /// Cuts more or less of the board away, from the side that is nearer to the viewer.
    pub(crate) fn cut_board_3d(&mut self, cut: f32, along: bool, cx: &mut Context<Self>) {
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
        let corners = self.pane_corners(self.board_3d.pane);
        let mut out = self.board_3d_tags(cx);
        out.extend(self.doughnut_tag(cx));
        out.extend(self.board_3d_names().map(IntoElement::into_any_element));
        out.push(self.board_3d_cube(cx).into_any_element());
        vec![
            div()
                .absolute()
                .inset_0()
                .rounded_bl(corners.bottom_left)
                .rounded_br(corners.bottom_right)
                .overflow_hidden()
                .opacity(part)
                .children(out)
                .into_any_element(),
        ]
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
                tag(theme)
                    .absolute()
                    .right(px(right))
                    .top(px(y - 11.))
                    .child(swatch(self.layer_colour(i)))
                    .child(name)
                    .into_any_element(),
            )
        };
        self.design.facts.copper.iter().enumerate().filter_map(tag).collect()
    }
}

/// A few words beside something in the picture.
pub(super) fn tag(theme: &Theme) -> Div {
    div()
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
}
