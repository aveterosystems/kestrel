//! Numbering the parts of the schematic.

use ecad_edit::schematic::{Count, Order};
use gpui::{AnyElement, Context, IntoElement, Styled, div, prelude::*, px};

use crate::{
    drafting::Reach,
    widgets::{Seg, button, choice, heading, main_button, seg, tick},
    workspace::Workspace,
};

const REACHES: [(Reach, &str); 3] = [
    (Reach::All, "Everything"),
    (Reach::Sheet, "This sheet"),
    (Reach::Selection, "Selected"),
];
const ORDERS: [(Order, &str); 2] = [(Order::Across, "Across first"), (Order::Down, "Down first")];
const COUNTS: [(Count, &str); 3] = [
    (Count::From(1), "1"),
    (Count::HundredForEachPage, "101, 201"),
    (Count::ThousandForEachPage, "1001, 2001"),
];

impl Workspace {
    pub(super) fn numbering_popover(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let chosen = self.drafting.numbering;
        let about = match self.count_unnumbered() {
            (0, all) => format!("All {all} parts have a number."),
            (without, all) => format!("{without} of {all} parts have no number."),
        };
        let reach = REACHES.iter().position(|(reach, _)| *reach == chosen.reach);
        let order = ORDERS.iter().position(|(order, _)| *order == chosen.order);
        let count = COUNTS.iter().position(|(count, _)| *count == chosen.count);
        let again =
            tick("again", "Number all of them anew", chosen.again, theme).on_click(cx.listener(|this, _, _, cx| {
                this.drafting.numbering.again = !this.drafting.numbering.again;
                cx.notify();
            }));
        let number = main_button("number", "Number", theme)
            .debug_selector(|| "number".into())
            .flex_1()
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.number_parts(cx);
            }));
        let clear = button("clear", "Take numbers away", theme)
            .debug_selector(|| "clear".into())
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.clear_numbers(cx);
            }));
        vec![
            heading("Number the parts").into_any_element(),
            div().mb(px(8.)).text_color(theme.ink3).child(about).into_any_element(),
            seg(
                "reach",
                Seg::Wide,
                REACHES.map(|(_, name)| choice(name)).into(),
                reach,
                theme,
                cx,
                |this, n, _, cx| {
                    this.drafting.numbering.reach = REACHES[n].0;
                    cx.notify();
                },
            )
            .into_any_element(),
            heading("Order on a sheet").into_any_element(),
            seg(
                "order",
                Seg::Wide,
                ORDERS.map(|(_, name)| choice(name)).into(),
                order,
                theme,
                cx,
                |this, n, _, cx| {
                    this.drafting.numbering.order = ORDERS[n].0;
                    cx.notify();
                },
            )
            .into_any_element(),
            heading("Pages start at").into_any_element(),
            seg(
                "count",
                Seg::Wide,
                COUNTS.map(|(_, name)| choice(name)).into(),
                count,
                theme,
                cx,
                |this, n, _, cx| {
                    this.drafting.numbering.count = COUNTS[n].0;
                    cx.notify();
                },
            )
            .into_any_element(),
            div().mt(px(8.)).flex().child(again).into_any_element(),
            div()
                .mt(px(10.))
                .flex()
                .gap(px(6.))
                .child(clear)
                .child(number)
                .into_any_element(),
        ]
    }
}
