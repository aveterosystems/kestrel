//! What closes the holes of the selected vias: an IPC-4761 type to choose, and each part of it to switch.

use ecad_edit::{Command, CoverPart, Item, Setting};
use ecad_model::{Cover, Via};
use ecad_rules::{IPC_4761, Ipc4761, cover_of};
use gpui::{
    AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Stateful, Styled, Window, div, prelude::*, px,
};

use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{mixed_switch, mixed_tick, opens, row_chooser, rows::named},
    workspace::Workspace,
};

/// A part done at one end of the hole, made from the side it is on.
type SidedPart = fn(usize) -> CoverPart;

/// What is done at either end of the hole, then to all of it.
const SIDED: [(&str, SidedPart); 3] = [
    ("Tented", CoverPart::Tented),
    ("Covered", CoverPart::Covered),
    ("Plugged", CoverPart::Plugged),
];
const WHOLE: [(&str, CoverPart); 2] = [("Filled", CoverPart::Filled), ("Capped", CoverPart::Capped)];
const SIDES: [&str; 2] = ["Top", "Bottom"];

/// How wide the column of each side is.
const SIDE: f32 = 52.;

impl Workspace {
    /// The section for the vias among what is selected. Nothing when there are none.
    pub(super) fn via_cover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let vias = self.chosen_vias();
        let first = vias.first()?;
        let own = vias.iter().all(|via| via.cover == first.cover).then_some(first.cover);
        let board = &self.design.board;
        let done: Vec<Cover> = vias.iter().map(|via| cover_of(board, via)).collect();
        let kind = own.as_ref().map_or("Mixed", Ipc4761::name_of);
        let mut body = vec![self.cover_row(own, kind, cx)];
        let on = |part: CoverPart| same(done.iter().map(|cover| part.of(cover))).flatten();
        let titles = SIDES.map(|side| div().w(px(SIDE)).flex().justify_end().child(side));
        body.push(
            div()
                .flex()
                .justify_end()
                .text_color(self.theme.ink3)
                .children(titles)
                .into_any_element(),
        );
        for (name, part) in SIDED {
            let switches = (0..2).map(|side| {
                let label = format!("{name} {}", SIDES[side].to_lowercase());
                let switch = mixed_switch(SharedString::from(label.clone()), label, on(part(side)), &self.theme);
                let switch = self.cover_switch(switch, part(side), on(part(side)), cx);
                div().w(px(SIDE)).flex().justify_end().child(switch)
            });
            let row = div()
                .flex()
                .items_center()
                .min_h(px(26.))
                .child(div().flex_1().child(name));
            body.push(row.children(switches).into_any_element());
        }
        let rows = WHOLE.map(|(name, part)| {
            let tick = mixed_tick(name, name, on(part), &self.theme);
            div()
                .flex()
                .child(self.cover_switch(tick, part, on(part), cx))
                .into_any_element()
        });
        body.extend(rows);
        Some(self.section("Protection", kind, body, window, cx))
    }

    /// Switches one part for all the vias selected: on unless all of them have it.
    fn cover_switch(
        &self,
        switch: Stateful<Div>,
        part: CoverPart,
        on: Option<bool>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        switch.on_click(cx.listener(move |this, _, _, cx| {
            let to = Setting::CoverPart(part, Some(on != Some(true)));
            this.edit(
                &Command::Set {
                    items: this.selection.things(),
                    to,
                },
                cx,
            );
        }))
    }

    /// The type that the vias say, to choose another.
    fn cover_row(&self, own: Option<Cover>, kind: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let button = row_chooser("viacover", "Protection", kind, &self.theme).debug_selector(|| "via cover".into());
        let opened = opens(button, cx, move |this, at, window, cx| {
            let list = cover_lines(own);
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        named(&self.theme, "IPC-4761", div().child(opened)).into_any_element()
    }

    fn chosen_vias(&self) -> Vec<&Via> {
        let vias = &self.design.board.vias;
        let chosen = self.selection.things().into_iter();
        chosen
            .filter_map(|item| match item {
                Item::Via(n) => vias.get(n as usize),
                _ => None,
            })
            .collect()
    }
}

/// Leaving it all to the board, then every type.
fn cover_lines(own: Option<Cover>) -> Vec<Option<MenuLine>> {
    let line = |name: &'static str, cover: Cover| {
        let line = MenuLine::new(name, move |this: &mut Workspace, _, cx| {
            let to = Setting::Cover(cover);
            this.edit(
                &Command::Set {
                    items: this.selection.things(),
                    to,
                },
                cx,
            );
        });
        Some(line.on(own == Some(cover)))
    };
    let types = IPC_4761.iter().map(|kind| line(kind.name, kind.cover));
    [line("From board setup", Cover::default()), None]
        .into_iter()
        .chain(types)
        .collect()
}

/// The one value they all have, or `None` when they differ.
pub(super) fn same<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|value| value == first).then_some(first)
}
