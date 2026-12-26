//! The style of all sheets: which letters they are drawn with, and whether symbols are drawn as they are, the European
//! or the American way.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ecad_render::{Lettering, SheetStyle, SymbolStyle};
use gpui::{AnyElement, Context, IntoElement, Styled, div, prelude::*, px};

use crate::{
    design::Design,
    drawings::net_colours::{self, NetColourMode},
    widgets::{Seg, choice, heading, seg, tick},
    workspace::Workspace,
};

const STYLES: [(&str, SymbolStyle); 3] = [
    ("As drawn", SymbolStyle::AsDrawn),
    ("European", SymbolStyle::European),
    ("US", SymbolStyle::American),
];

impl Workspace {
    /// What the user chose, with the colours of nets that the project gives. No file of the design knows of the choice.
    pub(crate) fn sheet_style(&self) -> SheetStyle {
        SheetStyle {
            lettering: if self.settings.kicad_letters {
                Lettering::KiCad
            } else {
                Lettering::Plex
            },
            symbols: self.settings.symbol_style,
            variant: self.design.sheet_style.variant.clone(),
            net_colours: (self.settings.net_colours != NetColourMode::Off)
                .then(|| net_colours::of_sheets(&self.design.board.net_settings)),
        }
    }

    pub(crate) fn switch_lettering(&mut self, cx: &mut Context<Self>) {
        self.settings.kicad_letters = !self.settings.kicad_letters;
        self.sheet_style_changed(cx);
    }

    pub(crate) fn set_symbol_style(&mut self, style: SymbolStyle, cx: &mut Context<Self>) {
        self.settings.symbol_style = style;
        self.sheet_style_changed(cx);
    }

    pub(crate) fn sheet_style_changed(&mut self, cx: &mut Context<Self>) {
        self.save_settings_soon(cx);
        self.follow_sheet_style(cx);
        cx.notify();
    }

    /// Draws the sheets again if they are not in the style the user chose. Until they are here the old ones stay.
    pub(crate) fn follow_sheet_style(&mut self, cx: &mut Context<Self>) {
        let sheet_style = self.sheet_style();
        if self.design.sheet_style != sheet_style {
            // Whatever is drawn anew from now on is in it already.
            self.design = Arc::new(Design {
                sheet_style,
                ..(*self.design).clone()
            });
        }
        // While the nets are worked out after an edit, the sheets are drawn anew with them, and then this is asked again.
        if self.design.is_in_style() || self.drafting.is_behind() {
            return;
        }
        let design = self.design.clone();
        let work = {
            let design = design.clone();
            move || design.draw_sheets()
        };
        let drawn = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)) });
        cx.spawn(async move |this, cx| {
            let drawn = drawn.await;
            let _ = this.update(cx, |this, cx| {
                let Ok(sheets) = drawn else {
                    this.flash("Couldn't redraw the sheets (internal error).", cx);
                    return;
                };
                let now = &this.design;
                let is_same = Arc::ptr_eq(&now.schematic, &design.schematic) && Arc::ptr_eq(&now.nets, &design.nets);
                if !is_same || now.sheet_style != design.sheet_style {
                    return this.follow_sheet_style(cx);
                }
                this.design = Arc::new(Design {
                    sheets,
                    ..(**now).clone()
                });
                this.show_draft(cx);
                this.light_sheet(None, cx);
            });
        })
        .detach();
    }

    /// Both choices, with what they are about.
    pub(crate) fn sheet_style_choices(&self, cx: &mut Context<Self>) -> [AnyElement; 4] {
        let (theme, settings) = (&self.theme, &self.settings);
        let on = STYLES.iter().position(|(_, style)| *style == settings.symbol_style);
        let names = STYLES.iter().map(|(name, _)| choice(*name)).collect();
        let about = "Changes how resistors, capacitors and breakers are drawn. Your files aren't changed.";
        [
            heading("Schematics").into_any_element(),
            seg("symbols", Seg::Wide, names, on, theme, cx, |this, i, _, cx| {
                this.set_symbol_style(STYLES[i].1, cx);
            })
            .into_any_element(),
            div().my(px(8.)).text_color(theme.ink3).child(about).into_any_element(),
            tick("letters", "KiCad's lettering", settings.kicad_letters, theme)
                .on_click(cx.listener(|this, _, _, cx| this.switch_lettering(cx)))
                .into_any_element(),
        ]
    }
}
