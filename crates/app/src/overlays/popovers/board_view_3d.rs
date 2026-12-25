//! What the board shows in 3D: how far apart the layers are, where it is cut, perspective, parts and mask colour.

use gpui::{AnyElement, Context, IntoElement, Styled, div, prelude::*, px, rgb};

use crate::{
    drawings::board_3d::{MASKS, Options3d},
    overlays::popovers::slide_row,
    widgets::{heading, press, quiet, slider, tick, tip},
    workspace::Workspace,
};

/// One of the things in 3D that can be shown or not.
type Option3d = fn(&mut Options3d) -> &mut bool;

impl Workspace {
    pub(super) fn board_3d_options(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![heading("In 3D").into_any_element()];
        out.extend(self.board_3d_sliders(cx));
        out.extend(self.board_3d_ticks(cx));
        out.push(heading("Mask colour").into_any_element());
        out.push(self.mask_colours(cx));
        out
    }

    fn board_3d_sliders(&self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let (theme, options) = (&self.theme, &self.board_3d.options);
        let along = options.along;
        let spread = slider(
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
        );
        let cut = slider(
            "cut",
            "Cut through the board",
            options.cut,
            true,
            theme,
            cx,
            move |this, v, _, cx| this.cut_board_3d(v, along, cx),
        );
        let way = quiet("way", if along { "Along" } else { "Across" }, false, theme)
            .tooltip(tip(theme, "Cut across the board, or along it", String::new()))
            .on_click(cx.listener(move |this, _, _, cx| this.cut_board_3d(this.board_3d.options.cut, !along, cx)));
        [
            slide_row("Separate", spread).into_any_element(),
            slide_row("Cut", cut).child(way).into_any_element(),
        ]
    }

    fn board_3d_ticks(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let options = &self.board_3d.options;
        let drawer = self.board_3d.canvas.read(cx).drawer();
        let found = match drawer.missing() {
            0 => String::new(),
            1 => "One 3D model could not be found, so Kestrel built its own from the package's sizes.".to_owned(),
            n => format!("{n} 3D models could not be found, so Kestrel built its own from the packages' sizes."),
        };
        let blocks = drawer.blocks();
        let about = match &blocks[..] {
            [] => found,
            [one] => format!("{found} No family fits {one}, so a see-through block stands for it."),
            [first @ .., last] => format!(
                "{found} No family fits {} or {last}, so see-through blocks stand for them.",
                first.join(", ")
            ),
        };
        let run = |id: &'static str, name: &'static str, on: bool| {
            tick(id, name, on, theme).on_click(cx.listener(move |this, _, window, cx| this.run(id, window, cx)))
        };
        let parts = run("bodies", "Parts", options.parts).when(!about.is_empty(), |s| {
            s.tooltip(tip(theme, about, self.keys.text("bodies")))
        });
        let shown: [(&str, bool, Option3d); 3] = [
            ("Parts not placed", options.not_placed, |o| &mut o.not_placed),
            ("Solder mask", options.mask, |o| &mut o.mask),
            ("Board material", options.board, |o| &mut o.board),
        ];
        let shown = shown.map(|(name, on, of)| {
            tick(name, name, on, theme).on_click(cx.listener(move |this, _, _, cx| {
                let on = of(&mut this.board_3d.options);
                *on = !*on;
                cx.notify();
            }))
        });
        let flat = run("ortho", "Flat, at true scale", options.flat);
        [parts]
            .into_iter()
            .chain(shown)
            .chain([flat])
            .map(IntoElement::into_any_element)
            .collect()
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
