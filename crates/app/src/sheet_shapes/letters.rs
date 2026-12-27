//! How the letters of texts and labels on a sheet look, in the properties: of those that are selected, or of the next
//! text while the tool for it is in hand.

use ecad_edit::schematic::{Setting, SheetItem};
use ecad_model::{HAlign, LabelKind, Nm, Schematic, Sheet, TextStyle, VAlign};
use ecad_nets::Item;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::{figures::Figure, looks::cells, section::same};
use crate::{
    widgets::{Seg, chip, choice, seg},
    workspace::Workspace,
};

const ACROSS: [(HAlign, &str); 3] = [
    (HAlign::Left, "Left"),
    (HAlign::Centre, "Centre"),
    (HAlign::Right, "Right"),
];
const DOWN: [(VAlign, &str); 3] = [
    (VAlign::Top, "Top"),
    (VAlign::Middle, "Middle"),
    (VAlign::Bottom, "Bottom"),
];

/// One thing about letters, and what it becomes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Lettering {
    Height(Nm),
    Bold(bool),
    Italic(bool),
    Across(HAlign),
    Down(VAlign),
}

impl Lettering {
    fn on(self, style: &TextStyle) -> TextStyle {
        let mut style = style.clone();
        match self {
            Self::Height(height) => style.size = (height, height),
            Self::Bold(on) => style.bold = on,
            Self::Italic(on) => style.italic = on,
            Self::Across(h) => style.h = h,
            Self::Down(v) => style.v = v,
        }
        style
    }
}

/// The letters of a text, a label or a cell that is selected.
struct Lettered {
    item: SheetItem,
    style: TextStyle,
    /// Labels stand on their wire, so only texts have another side at their place.
    is_text: bool,
    is_boxed: bool,
}

impl Lettered {
    /// Those of all cells for a table, and none of what has no letters of its own.
    fn of(schematic: &Schematic, item: SheetItem) -> Vec<Self> {
        let Some(sheet) = schematic.sheets.get(item.sheet as usize) else {
            return vec![];
        };
        let cells = cells(sheet, item.item).map(|(cell, of)| Self {
            item: SheetItem { item: cell, ..item },
            style: of.style.clone(),
            is_text: true,
            is_boxed: true,
        });
        cells.chain(Self::of_one(sheet, item)).collect()
    }

    fn of_one(sheet: &Sheet, item: SheetItem) -> Option<Self> {
        let is_boxed = matches!(item.item, Item::Text(n) if sheet.texts.get(n as usize)?.boxed.is_some());
        let style = match item.item {
            Item::Text(n) => &sheet.texts.get(n as usize)?.style,
            Item::Label(n) => {
                let label = sheet.labels.get(n as usize)?;
                (label.kind != LabelKind::Directive).then_some(&label.style)?
            }
            Item::SheetPin(n, k) => &sheet.children.get(n as usize)?.pins.get(k as usize)?.style,
            _ => return None,
        };
        Some(Self {
            item,
            style: style.clone(),
            is_text: matches!(item.item, Item::Text(_)),
            is_boxed,
        })
    }
}

impl Workspace {
    /// The rows for the letters of what is selected, or of the next text. None where nothing has letters.
    pub(crate) fn letter_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let chosen = self.chosen_letters();
        let next = if chosen.is_empty() { self.next_letters() } else { None };
        let (styles, is_text, is_boxed) = match next {
            Some(next) => (vec![next.clone()], true, self.tool == super::TEXT_BOX),
            None => (
                chosen.iter().map(|one| one.style.clone()).collect(),
                chosen.iter().all(|one| one.is_text),
                chosen.iter().all(|one| one.is_boxed),
            ),
        };
        if styles.is_empty() {
            return vec![];
        }
        let height = self.sheet_figure_row(Figure::TextHeight, same(&styles, |s| s.size.1), window, cx);
        let chips = div()
            .flex()
            .gap(px(5.))
            .pt(px(5.))
            .child(self.letter_chip("sheetbold", "Bold", same(&styles, |s| s.bold), Lettering::Bold, cx))
            .child(self.letter_chip(
                "sheetitalic",
                "Italic",
                same(&styles, |s| s.italic),
                Lettering::Italic,
                cx,
            ));
        let mut rows = vec![height, chips.into_any_element()];
        if is_text {
            let on = same(&styles, |s| s.h);
            rows.push(self.align_row("sheetacross", &ACROSS, on, Lettering::Across, cx));
        }
        if is_text && is_boxed {
            let on = same(&styles, |s| s.v);
            rows.push(self.align_row("sheetdown", &DOWN, on, Lettering::Down, cx));
        }
        rows
    }

    fn chosen_letters(&self) -> Vec<Lettered> {
        let (schematic, items) = self.things_on_show();
        items
            .into_iter()
            .flat_map(|item| Lettered::of(schematic, item))
            .collect()
    }

    fn letter_chip(
        &self,
        id: &'static str,
        name: &'static str,
        on: Option<bool>,
        to: fn(bool) -> Lettering,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        chip(id, name, on, &self.theme)
            .debug_selector(move || format!("letters {name}"))
            .on_click(cx.listener(move |this, _, _, cx| this.give_lettering(to(on != Some(true)), cx)))
    }

    fn align_row<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        sides: &'static [(T, &'static str); 3],
        on: Option<T>,
        to: fn(T) -> Lettering,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let names = sides.iter().map(|(_, name)| choice(*name)).collect();
        let on = on.and_then(|on| sides.iter().position(|(side, _)| *side == on));
        let row = seg(id, Seg::Wide, names, on, &self.theme, cx, move |this, n, _, cx| {
            this.give_lettering(to(sides[n].0), cx)
        });
        div().mt(px(6.)).child(row.w_full()).into_any_element()
    }

    /// Changes one thing about the letters of what is selected, as one step, and about those of the next text while the
    /// tool for it is in hand.
    pub(super) fn give_lettering(&mut self, to: Lettering, cx: &mut Context<Self>) {
        let chosen = self.chosen_letters().into_iter();
        if let Some(next) = self.next_letters() {
            *next = to.on(next);
            cx.notify();
        }
        let changed = chosen.filter_map(|one| {
            let style = to.on(&one.style);
            (style != one.style).then_some((one.item, Setting::Style(style)))
        });
        self.set_each(changed.collect(), false, cx);
    }
}
