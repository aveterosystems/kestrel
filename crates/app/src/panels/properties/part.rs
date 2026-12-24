//! One part.

use ecad_model::Footprint;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    design::names::{by_name, unbarred},
    panels::properties::rows::{Rows, cells, pairs, row, text},
    widgets::link,
    workspace::{View, Workspace},
};

/// How many pins show before the user asks for all.
const FEW_PINS: usize = 18;

impl Workspace {
    pub(super) fn part_properties(
        &mut self,
        part: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let design = self.design.clone();
        let Some(footprint) = design.board.footprints.get(part) else {
            return vec![];
        };
        let mut out = vec![self.part_heading(footprint, cx)];
        // Without a board a part has no copper and no place.
        if design.has_board {
            out.push(self.footprint_picture(part));
            out.push(self.part_position(part, footprint, window, cx));
        }
        out.push(self.part_pins(footprint, window, cx));
        out.push(self.part_library(part, footprint, window, cx));
        out
    }

    fn part_heading(&self, footprint: &Footprint, cx: &mut Context<Self>) -> AnyElement {
        let design = &self.design;
        let mut buttons = vec![self.command_button("rotate", "Rotate", cx)];
        if self.view == View::Schematic {
            buttons.push(self.command_button("mirror", "Mirror", cx));
            if design.has_board {
                buttons.push(self.command_button("vboard", "On board", cx));
            }
        } else {
            buttons.push(self.command_button("lock", if footprint.locked { "Unlock" } else { "Lock" }, cx));
            buttons.push(self.command_button("side", "Other side", cx));
            if self.view == View::Board {
                buttons.push(self.command_button("vsch", "In schematic", cx));
            }
        }
        self.heading(footprint.reference().to_owned(), footprint.value().to_owned(), buttons)
    }

    fn part_position(
        &mut self,
        part: usize,
        footprint: &Footprint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme.clone();
        let unit = self.unit();
        let at = footprint.place.at;
        let boxes = [
            ("X", unit.show(at.x as f64, 3)),
            ("Y", unit.show(at.y as f64, 3)),
            ("Angle", format!("{}", (footprint.place.angle * 100.).round() / 100.)),
        ];
        let boxes = div()
            .flex()
            .gap(px(6.))
            .children(boxes.map(|(name, v)| {
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(12.)).text_color(theme.ink3).mb(px(1.)).child(name))
                    .child(
                        div()
                            .h(px(27.))
                            .px(px(9.))
                            .flex()
                            .items_center()
                            .rounded(px(7.))
                            .bg(theme.field)
                            .child(v),
                    )
            }))
            .into_any_element();
        let note = format!("{}, {}", self.part_side(part), unit.name());
        let height = self.board_3d.canvas.read(cx).drawer().height(part);
        let height = height.map(|h| pairs(&theme, vec![row("Height", unit.full(h, 2))]));
        let rows = std::iter::once(boxes).chain(height).collect();
        self.section("Position", note, rows, window, cx)
    }

    fn part_pins(&mut self, footprint: &Footprint, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let mut pads: Vec<_> = footprint.pads.iter().filter(|p| !p.number.is_empty()).collect();
        pads.sort_by(|a, b| by_name(&a.number, &b.number));
        pads.dedup_by(|a, b| a.number == b.number);
        let shown = if self.all_pins || pads.len() <= FEW_PINS {
            pads.len()
        } else {
            FEW_PINS
        };
        let mut pins: Vec<AnyElement> = pads[..shown]
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let number = div()
                    .text_color(theme.ink3)
                    .child(p.number.to_string())
                    .into_any_element();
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
                        link("allpins", format!("Show all {}", pads.len()), &theme).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.all_pins = true;
                                cx.notify();
                            },
                        )),
                    )
                    .into_any_element(),
            );
        }
        self.section("Pins", pads.len().to_string(), pins, window, cx)
    }

    /// What it is, and where it comes from.
    fn part_library(
        &mut self,
        part: usize,
        footprint: &Footprint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let mut about: Rows = vec![];
        if let Some(a) = footprint.description.as_deref().filter(|a| !a.is_empty()) {
            about.push(row("About", a.to_owned()));
        }
        about.push(row("Footprint", self.part_footprint(part).to_owned()));
        if let Some(sheet) = design.sheet_of(footprint.reference()) {
            about.push(row("Sheet", design.sheet_name(sheet).to_owned()));
        }
        let about = pairs(&theme, about);
        self.section("Library", "", vec![about], window, cx)
    }
}
