//! One part.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    design::names::{by_name, unbarred},
    panels::properties::rows::{Rows, cells, pairs, row, text},
    widgets::link,
    workspace::{View, Workspace},
};

impl Workspace {
    pub(super) fn part_properties(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (t, d, u) = (self.theme.clone(), self.design.clone(), self.unit());
        let Some(f) = d.board.footprints.get(i) else {
            return vec![];
        };
        let mut buttons = vec![self.command_button("rotate", "Rotate", cx)];
        if self.view == View::Schematic {
            buttons.push(self.command_button("mirror", "Mirror", cx));
            if d.has_board {
                buttons.push(self.command_button("vboard", "On board", cx));
            }
        } else {
            buttons.push(self.command_button("lock", if f.locked { "Unlock" } else { "Lock" }, cx));
            buttons.push(self.command_button("side", "Other side", cx));
            if self.view == View::Board {
                buttons.push(self.command_button("vsch", "In schematic", cx));
            }
        }
        let mut out = vec![self.heading(f.reference().to_owned(), f.value().to_owned(), buttons)];

        let at = f.place.at;
        let boxes = [
            ("X", u.show(at.x as f64, 3)),
            ("Y", u.show(at.y as f64, 3)),
            ("Angle", format!("{}", (f.place.angle * 100.).round() / 100.)),
        ];
        let boxes = div()
            .flex()
            .gap(px(6.))
            .children(boxes.map(|(name, v)| {
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(12.)).text_color(t.ink3).mb(px(1.)).child(name))
                    .child(
                        div()
                            .h(px(27.))
                            .px(px(9.))
                            .flex()
                            .items_center()
                            .rounded(px(7.))
                            .bg(t.field)
                            .child(v),
                    )
            }))
            .into_any_element();
        // Without a board a part has no copper and no place.
        if d.has_board {
            out.push(self.footprint_picture(i));
            let note = format!("{}, {}", self.part_side(i), u.name());
            out.push(self.section("Position", note, vec![boxes], window, cx));
        }

        let mut pads: Vec<_> = f.pads.iter().filter(|p| !p.number.is_empty()).collect();
        pads.sort_by(|a, b| by_name(&a.number, &b.number));
        pads.dedup_by(|a, b| a.number == b.number);
        let shown = if self.all_pins || pads.len() <= 18 {
            pads.len()
        } else {
            18
        };
        let mut pins: Vec<AnyElement> = pads[..shown]
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let number = div().text_color(t.ink3).child(p.number.to_string()).into_any_element();
                let name = p.function.as_deref().filter(|n| **n != *p.number).unwrap_or_default();
                let name = unbarred(name);
                let net = div().flex().justify_end().child(self.net_link(("pin", k), p.net, cx));
                cells(vec![(36., number), (0., text(name)), (-110., net.into_any_element())]).into_any_element()
            })
            .collect();
        if shown < pads.len() {
            pins.push(
                div()
                    .mt(px(2.))
                    .mb(px(6.))
                    .flex()
                    .child(
                        link("allpins", format!("Show all {}", pads.len()), &t).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.all_pins = true;
                                cx.notify();
                            },
                        )),
                    )
                    .into_any_element(),
            );
        }
        out.push(self.section("Pins", pads.len().to_string(), pins, window, cx));

        let mut about: Rows = vec![];
        if let Some(a) = f.description.as_deref().filter(|a| !a.is_empty()) {
            about.push(row("About", a.to_owned()));
        }
        about.push(row("Footprint", self.part_footprint(i).to_owned()));
        if let Some(s) = d.sheet_of(f.reference()) {
            about.push(row("Sheet", d.sheet_name(s).to_owned()));
        }
        let about = pairs(&t, about);
        out.push(self.section("Library", "", vec![about], window, cx));
        out
    }
}
