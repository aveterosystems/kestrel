//! What the board shows: presets of layers, saved views, how strongly each kind of thing is drawn, and the 3D parts.

use gpui::{AnyElement, Context, Div, IntoElement, Styled, Window, div, prelude::*, px};

use crate::{
    drawings::net_colours::NetColourMode,
    drawings::seeing::{Style, WEAKEST_FRONT},
    drawings::shows::{EXTRAS, OtherLayers, PRINTED_LAYERS, STRENGTHS},
    widgets::{Seg, button, choice, heading, seg, slide_row, slider, tick},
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
        out.extend(self.see_through_rows(cx));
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
        if self.settings.net_colours == NetColourMode::Copper {
            let names = Style::ALL.map(|(_, name)| choice(name)).into();
            let on = Style::ALL.iter().position(|s| s.0 == self.settings.seeing.net_style);
            let styles = seg("netstyle", Seg::Wide, names, on, theme, cx, |this, i, _, cx| {
                this.see(cx, |seeing| seeing.net_style = Style::ALL[i].0);
            });
            out.push(div().pt(px(6.)).child(styles).into_any_element());
        }
        if self.board_3d.shown {
            out.extend(self.board_3d_options(cx));
        }
        out
    }

    /// Whether what is under the current layer shows through it, and how strong it then is. With the others hidden there
    /// is nothing to see there.
    fn see_through_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let seeing = self.settings.seeing;
        let is_alone = self.board_shows.others == OtherLayers::Hide;
        let through = tick("through", "See through the current layer", seeing.through, theme)
            .debug_selector(|| "through".into())
            .when(is_alone, |s| s.opacity(0.5))
            .on_click(cx.listener(|this, _, _, cx| this.see(cx, |seeing| seeing.through = !seeing.through)));
        let mut out = vec![through.into_any_element()];
        if is_alone && seeing.through {
            let why = div()
                .text_color(theme.ink3)
                .child("No effect while the other layers are hidden.");
            out.push(why.into_any_element());
        } else if seeing.through {
            let room = 1. - WEAKEST_FRONT;
            let at = (seeing.front - WEAKEST_FRONT) / room;
            let front = slider("front", "Current layer", at, true, theme, cx, move |this, v, _, cx| {
                this.see(cx, |seeing| seeing.front = WEAKEST_FRONT + v * room);
            });
            out.push(
                slide_row("Current", front)
                    .child(self.per_cent(seeing.front))
                    .into_any_element(),
            );
        }
        out
    }

    /// A share at the end of a slider's row.
    pub(crate) fn per_cent(&self, share: f32) -> Div {
        div()
            .w(px(40.))
            .text_right()
            .text_size(px(12.))
            .text_color(self.theme.ink3)
            .child(format!("{:.0}%", share * 100.))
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
        .child(self.per_cent(v))
        .into_any_element()
    }
}
