//! What the board shows: presets of layers, saved views, how strongly each kind of thing is drawn, and the 3D parts.

use gpui::{AnyElement, Context, IntoElement, Styled, Window, div, prelude::*, px};

use crate::{
    drawings::net_colours::NetColourMode,
    drawings::shows::{EXTRAS, PRINTED_LAYERS, STRENGTHS},
    overlays::popovers::slide_row,
    widgets::{Seg, button, choice, heading, seg, slider, tick},
    workspace::Workspace,
};

/// Whether a layer shows, given its role and whether it is on the outside.
type Keep = fn(&str, bool) -> bool;

impl Workspace {
    pub(super) fn board_view_popover(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let mut out = vec![heading("Layers").into_any_element()];
        out.push(self.layer_presets(cx));
        for (i, name) in self.settings.views.keys().cloned().enumerate() {
            let (mine, gone) = (name.clone(), name.clone());
            out.push(self.saved_row(
                i,
                "view",
                name,
                false,
                cx.listener(move |this, _, _, cx| {
                    if let Some(v) = this.settings.views.get(&mine) {
                        this.board_shows.load(v);
                    }
                    cx.notify();
                }),
                None,
                cx.listener(move |this, _, _, cx| {
                    this.settings.views.remove(&gone);
                    this.save_settings_soon(cx);
                    cx.notify();
                }),
            ));
        }
        let save = cx.listener(|this, _, window, cx| this.save_view(window, cx));
        out.push(self.save_row(&self.inputs.view, "Save", save, window, cx));
        out.push(heading("Strength").into_any_element());
        out.extend((0..STRENGTHS.len()).map(|i| self.strength_slider(i, cx)));
        out.push(heading("Show").into_any_element());
        // The printed layers have their tabs in the strip under the board.
        let others = EXTRAS.into_iter().filter(|e| PRINTED_LAYERS.iter().all(|p| p.0 != e.0));
        out.extend(others.map(|(id, name, _)| {
            tick(id, name, self.board_shows.extras.contains(id), theme)
                .on_click(cx.listener(move |this, _, _, cx| this.show_extra(id, cx)))
                .into_any_element()
        }));
        out.push(heading("Net colours").into_any_element());
        let names = NetColourMode::ALL.map(|(_, name)| choice(name)).into();
        let on = Some(self.settings.net_colours.place());
        let modes = seg("netcolours", Seg::Wide, names, on, theme, cx, |this, i, _, cx| {
            this.set_net_colours(NetColourMode::ALL[i].0, cx);
        });
        out.push(modes.into_any_element());
        if self.board_3d.shown {
            out.extend(self.board_3d_options(cx));
        }
        out
    }

    /// Shows a whole kind of copper layers at once.
    fn layer_presets(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let count = self.board_shows.seen.len();
        let presets: [(&str, Keep); 4] = [
            ("All", |_, _| true),
            ("Signals", |role, _| !role.contains("Ground")),
            ("Ground", |role, _| role.contains("Ground")),
            ("Outer", |_, outer| outer),
        ];

        div()
            .flex()
            .gap(px(4.))
            .children(presets.into_iter().map(|(name, keep)| {
                button(name, name, theme)
                    .flex_1()
                    .px(px(6.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let role = &this.design.facts.role;
                        let seen: Vec<bool> = (0..count)
                            .map(|i| keep(role.get(i).map_or("", |r| r), i == 0 || i + 1 == count))
                            .collect();
                        // The layer being worked on has to be one that shows.
                        if let Some(first) = seen.iter().position(|s| *s) {
                            // A track on its way keeps its layer in sight rather than leaving it.
                            if this.routing.is_under_way() {
                                let mut seen = seen;
                                seen[this.board_shows.layer] = true;
                                this.board_shows.seen = seen;
                                return cx.notify();
                            }
                            if !seen[this.board_shows.layer] {
                                this.board_shows.layer = first;
                            }
                            this.board_shows.seen = seen;
                        } else {
                            this.flash(format!("No layer is named {}.", name.to_lowercase()), cx);
                        }
                        cx.notify();
                    }))
            }))
            .into_any_element()
    }

    /// How strongly one kind of thing is drawn.
    fn strength_slider(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let name = STRENGTHS[i];
        let v = self.board_shows.strength[i];

        slide_row(
            name,
            slider(("strength", i), name, v, true, theme, cx, move |this, v, _, cx| {
                this.board_shows.strength[i] = v;
                cx.notify();
            }),
        )
        .child(
            div()
                .w(px(40.))
                .text_right()
                .text_size(px(12.))
                .text_color(theme.ink3)
                .child(format!("{:.0}%", v * 100.)),
        )
        .into_any_element()
    }
}
