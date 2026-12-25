//! What the board shows: presets of layers, saved views, how strongly each kind of thing is drawn, and the 3D parts.

use gpui::{AnyElement, Context, IntoElement, Styled, Window, div, prelude::*, px, rgb};

use crate::{
    drawings::{
        board_3d::{MASKS, Options3d},
        shows::{EXTRAS, STRENGTHS},
    },
    overlays::popovers::slide_row,
    widgets::{button, heading, press, slider, tick, tip},
    workspace::Workspace,
};

/// Whether a layer shows, given its role and whether it is on the outside.
type Keep = fn(&str, bool) -> bool;

/// One of the things in 3D that can be shown or not.
type Option3d = fn(&mut Options3d) -> &mut bool;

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
        out.extend(EXTRAS.map(|(id, name, _)| {
            tick(id, name, self.board_shows.extras.contains(id), theme)
                .on_click(cx.listener(move |this, _, _, cx| this.show_extra(id, cx)))
                .into_any_element()
        }));
        if self.board_3d.shown {
            out.push(heading("In 3D").into_any_element());
            out.extend(self.board_3d_ticks(cx));
            out.push(heading("Mask colour").into_any_element());
            out.push(self.mask_colours(cx));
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

    fn board_3d_ticks(&self, cx: &mut Context<Self>) -> [AnyElement; 4] {
        let theme = &self.theme;
        let options = &self.board_3d.options;
        let list: [(&str, bool, Option3d); 4] = [
            ("Parts", options.parts, |o| &mut o.parts),
            ("Parts not placed", options.not_placed, |o| &mut o.not_placed),
            ("Solder mask", options.mask, |o| &mut o.mask),
            ("Board material", options.board, |o| &mut o.board),
        ];
        list.map(|(name, on, of)| {
            tick(name, name, on, theme)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let on = of(&mut this.board_3d.options);
                    *on = !*on;
                    cx.notify();
                }))
                .into_any_element()
        })
    }

    fn mask_colours(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let dots = MASKS.iter().enumerate().map(|(i, &(name, colour))| {
            let on = self.board_3d.options.colour == Some(i);
            press(name, name, theme)
                .aria_selected(on)
                .size(px(22.))
                .rounded(px(11.))
                .bg(rgb(colour))
                .border_1()
                .border_color(theme.line)
                .when(on, |s| s.border_2().border_color(theme.act))
                .tooltip(tip(theme, name, String::new()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.board_3d.options.colour = (!on).then_some(i);
                    this.board_3d.options.mask = true;
                    cx.notify();
                }))
        });
        div().flex().gap(px(8.)).py(px(4.)).children(dots).into_any_element()
    }
}
