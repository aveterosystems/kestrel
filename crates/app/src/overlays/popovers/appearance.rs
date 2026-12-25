//! Dark or light, the colour scheme, the letters of schematics, and the colour of each layer.
//! Dark or light, the colour scheme, how symbols are drawn, and the colour of each layer.

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, Styled, div, linear_color_stop, linear_gradient, prelude::*, px,
};

use crate::{
    overlays::popovers::{ColourOf, slide_row},
    theme::{Mode, SCHEMES, Scheme, hex, oklch},
    widgets::{Seg, choice, heading, press, quiet, seg, slider, tip},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn appearance_popover(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let looks = &self.settings.looks;
        let mut out = vec![heading("Appearance").into_any_element()];
        out.push(
            seg(
                "mode",
                Seg::Wide,
                vec![choice("Dark"), choice("Light")],
                Some(usize::from(looks.mode == Mode::Light)),
                theme,
                cx,
                |this, i, _, cx| this.restyle(cx, |l| l.mode = if i == 0 { Mode::Dark } else { Mode::Light }),
            )
            .into_any_element(),
        );
        out.push(heading("Scheme").into_any_element());
        out.push(self.schemes(cx));
        out.push(heading("Your own").into_any_element());
        out.extend(self.own_scheme(cx));
        out.extend(self.sheet_style_choices(cx));
        out.push(
            heading("Layer colours")
                .child(
                    quiet("reset", "Reset", false, theme)
                        .font_weight(FontWeight::NORMAL)
                        .on_click(cx.listener(|this, _, _, cx| this.restyle(cx, |l| l.my_layers().clear()))),
                )
                .into_any_element(),
        );
        out.extend(self.layer_colours(cx));
        out
    }

    fn schemes(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let looks = &self.settings.looks;
        let named = |n: &str| looks.scheme == n || (looks.scheme.is_empty() && n == SCHEMES[0].0);

        div()
            .flex()
            .gap(px(8.))
            .py(px(3.))
            .children(SCHEMES.map(|(name, scheme)| {
                let on = looks.own.is_none() && named(name);
                let (a, b) = (oklch(0.42, scheme.chroma * 0.0026, scheme.hue), hex(scheme.accent));
                press(name, name, theme)
                    .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
                    .size(px(22.))
                    .rounded(px(11.))
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(a, 0.49),
                        linear_color_stop(b, 0.51),
                    ))
                    .when(on, |s| {
                        let ring = div().absolute().inset(px(-4.)).rounded(px(15.)).border_2();
                        s.child(ring.border_color(theme.ink))
                    })
                    .tooltip(tip(theme, name, String::new()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.restyle(cx, |l| {
                            l.scheme = name.into();
                            l.own = None;
                        });
                    }))
            }))
            .into_any_element()
    }

    /// The tint, its strength and the accent, to make a scheme from.
    fn own_scheme(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let scheme = self.settings.looks.scheme();
        let paint = self.overlay.as_ref().and_then(|o| o.paint);
        let mut out = vec![];
        let own = move |this: &mut Self, cx: &mut Context<Self>, f: &dyn Fn(&mut Scheme)| {
            this.restyle(cx, |l| {
                let mut s = l.scheme();
                f(&mut s);
                l.own = Some(s);
            });
        };
        out.push(
            slide_row(
                "Tint",
                slider(
                    "tint",
                    "Tint",
                    scheme.hue / 360.,
                    false,
                    theme,
                    cx,
                    move |this, v, _, cx| {
                        own(this, cx, &|s| s.hue = v * 360.);
                    },
                ),
            )
            .into_any_element(),
        );
        out.push(
            slide_row(
                "Strength",
                slider(
                    "chroma",
                    "Strength",
                    scheme.chroma / 50.,
                    false,
                    theme,
                    cx,
                    move |this, v, _, cx| {
                        own(this, cx, &|s| s.chroma = v * 50.);
                    },
                ),
            )
            .into_any_element(),
        );
        out.push(
            self.colour_row("Accent".into(), ColourOf::Accent, scheme.accent, cx)
                .into_any_element(),
        );
        if paint == Some(ColourOf::Accent) {
            out.push(
                self.colour_editor(ColourOf::Accent, scheme.accent, cx)
                    .into_any_element(),
            );
        }
        out
    }

    fn layer_colours(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let looks = &self.settings.looks;
        let paint = self.overlay.as_ref().and_then(|o| o.paint);
        let mut out = vec![];
        let design = &self.design;
        let count = design.facts.copper.len();
        for pair in (0..count).collect::<Vec<_>>().chunks(2) {
            out.push(
                div()
                    .flex()
                    .gap(px(14.))
                    .children(pair.iter().map(|&i| {
                        let name = design.layer_name(design.facts.copper[i]).to_owned();
                        self.colour_row(name.into(), ColourOf::Layer(i), looks.layer(i, count), cx)
                    }))
                    .when(pair.len() == 1, |s| s.child(div().flex_1()))
                    .into_any_element(),
            );
            if let Some(ColourOf::Layer(i)) = paint
                && pair.contains(&i)
            {
                out.push(
                    self.colour_editor(ColourOf::Layer(i), looks.layer(i, count), cx)
                        .into_any_element(),
                );
            }
        }
        out
    }
}
