//! The style of all sheets: which letters they are drawn with, and whether symbols are drawn as they are, the European
//! or the American way.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ecad_render::{Lettering, PairRules, SheetStyle, SymbolStyle};
use gpui::{AppContext, Context};

use super::follow_board;
use crate::{design::Design, drawings::net_colours::NetColourMode, settings::Unit, workspace::Workspace};

pub(crate) const STYLES: [(SymbolStyle, &str); 3] = [
    (SymbolStyle::AsDrawn, "As drawn"),
    (SymbolStyle::European, "European (IEC)"),
    (SymbolStyle::American, "US (ANSI)"),
];

impl Workspace {
    /// What the user chose, with the colours of nets that the project gives. No file of the design knows of the choice.
    pub(crate) fn sheet_style(&self) -> SheetStyle {
        let signs = self.settings.signs;
        let mut style = SheetStyle {
            lettering: if self.settings.kicad_letters {
                Lettering::KiCad
            } else {
                Lettering::Plex
            },
            symbols: self.settings.symbol_style,
            variant: self.design.sheet_style.variant.clone(),
            net_colours: (self.settings.net_colours != NetColourMode::Off).then(Arc::default),
            power: signs.power,
            elsewhere: signs.elsewhere,
            pairs: signs.pairs.then(|| PairRules {
                in_mils: self.unit() == Unit::Mil,
                ..PairRules::default()
            }),
            readings: self.circuit_readings(),
            plotted: self.plotted_on_sheets(),
        };
        follow_board(&mut style, &self.design.board);
        style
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
}
