//! The small window to choose the columns of the bill of materials in, and to save them under a name.

use ecad_fab::Column;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::presets::BUILT_IN;
use crate::{
    layout::Rect,
    overlays::Popover,
    widgets::{Seg, choice, chooser, heading, opens, quiet, seg, tick, tip},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn open_columns(&mut self, at: Option<Rect>, window: &mut Window, cx: &mut Context<Self>) {
        self.bom.renaming = None;
        self.inputs
            .preset
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.open_popover(Popover::Columns, at, window, cx);
    }

    /// The button over the table that says which preset is on show.
    pub(crate) fn columns_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let name = self.settings.bom.name().unwrap_or("Own columns").to_owned();
        let button = chooser("bomcolumns", "Columns and presets", name, &self.theme)
            .debug_selector(|| "columns".into())
            .max_w(px(150.))
            .h(px(25.))
            .tooltip(tip(&self.theme, "Columns and presets", String::new()));
        opens(button, cx, |this, at, window, cx| {
            this.open_columns(Some(at), window, cx)
        })
        .into_any_element()
    }

    pub(crate) fn columns_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.list_parts();
        let mut out = vec![heading("Presets").into_any_element(), self.built_in_presets(cx)];
        out.extend(self.own_presets(cx));
        let save = cx.listener(|this, _, window, cx| this.save_preset(window, cx));
        let word = if self.bom.renaming.is_some() { "Rename" } else { "Save" };
        out.push(self.save_row(&self.inputs.preset, word, save, window, cx));
        out.push(heading("Columns").into_any_element());
        out.extend(self.column_ticks(cx));
        out.push(heading("Parts").into_any_element());
        out.push(self.not_fitted_tick(cx));
        out.push(
            div()
                .mt(px(12.))
                .text_color(self.theme.ink3)
                .child(
                    "Parts that are the same in every column share a line. Drag a title to move its column, or its \
                     edge to make it wider. The exported file has the same columns.",
                )
                .into_any_element(),
        );
        out
    }

    /// The presets that come with the app, with the one on show marked.
    pub(crate) fn built_in_presets(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = BUILT_IN.iter().position(|name| self.settings.bom.name() == Some(*name));
        let use_it =
            |this: &mut Self, i: usize, _: &mut Window, cx: &mut Context<Self>| this.use_preset(BUILT_IN[i], cx);
        seg(
            "presets",
            Seg::Wide,
            BUILT_IN.map(choice).into(),
            on,
            &self.theme,
            cx,
            use_it,
        )
        .into_any_element()
    }

    fn own_presets(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let row = |(i, name): (usize, &String)| {
            let [chosen, renamed, deleted] = [name.clone(), name.clone(), name.clone()];
            let rename = quiet(("rename", i), "Rename", false, &self.theme)
                .aria_label(format!("Rename the preset {name}"))
                .on_click(cx.listener(move |this, _, window, cx| this.rename_preset(renamed.clone(), window, cx)));
            self.saved_row(
                i,
                "preset",
                name.clone(),
                self.settings.bom.name() == Some(name.as_str()),
                cx.listener(move |this, _, _, cx| this.use_preset(&chosen, cx)),
                Some(rename.into_any_element()),
                cx.listener(move |this, _, _, cx| this.delete_preset(&deleted, cx)),
            )
        };
        self.settings.bom.own.keys().enumerate().map(row).collect()
    }

    fn column_ticks(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let list = &self.bom.list;
        let line = |(i, column): (usize, &Column)| {
            let on = list.columns.iter().any(|c| c.is(column));
            let name = column.title().to_owned();
            let column = column.clone();
            tick(("column", i), name, on, &self.theme)
                .on_click(cx.listener(move |this, _, _, cx| this.turn_column(&column, cx)))
                .into_any_element()
        };
        self.bom.offered.iter().enumerate().map(line).collect()
    }

    pub(crate) fn not_fitted_tick(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.bom.now.not_fitted;
        tick("notfitted", "List parts that are not fitted", on, &self.theme)
            .debug_selector(|| "List parts that are not fitted".into())
            .on_click(cx.listener(move |this, _, _, cx| this.change_columns(cx, |set| set.not_fitted = !on)))
            .into_any_element()
    }
}
