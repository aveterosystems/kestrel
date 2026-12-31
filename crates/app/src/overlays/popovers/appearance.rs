//! The colour scheme, which the Settings window shows.

use gpui::{AnyElement, Context, IntoElement, Styled, div, linear_color_stop, linear_gradient, prelude::*, px};

use crate::{
    colouring::Coloured,
    theme::{SCHEMES, Scheme, hex, oklch},
    widgets::{press, slide_row, slider, tip},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn schemes(&self, cx: &mut Context<Self>) -> AnyElement {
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
    pub(crate) fn own_scheme(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let scheme = self.settings.looks.scheme();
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
        let accent = self.colour_opener("accent", "Accent colour", Coloured::Accent, Some(scheme.accent), cx);
        let accent = div()
            .flex()
            .items_center()
            .min_h(px(28.))
            .justify_between()
            .child("Accent")
            .child(accent);
        out.push(accent.into_any_element());
        out
    }
}
