//! The pins of a part: the net each is on, and what else that net reaches.

use std::{collections::HashMap, rc::Rc, sync::Arc};

use ecad_model::{NetId, Pad};
use ecad_nets::{Item, Page};
use ecad_text::unescape;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    design::{Design, join::drawn_pads, names::by_name},
    widgets::{small_button, tip},
    workspace::{View, Workspace},
};

/// How many pins show before the user asks for all, and how many may be there without asking.
const SHOWN: usize = 5;
const FEW: usize = 6;

/// How many parts are named behind a net. With more, the last name gives way to how many are left.
const NAMED: usize = 3;

impl Workspace {
    /// The section for a part with this reference, whose footprint has its `own` pads if the board has it.
    /// None for one without pins, such as a mounting hole.
    pub(super) fn part_pins(
        &mut self,
        reference: &str,
        own: &[Pad],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let design = self.design.clone();
        // The board may not be updated yet, so on a sheet its symbols say what is joined.
        let drawn = match self.view {
            View::Schematic => drawn_pads(&design, reference),
            _ => vec![],
        };
        let pads = if drawn.is_empty() { own } else { &drawn };
        let mut pads: Vec<_> = pads.iter().filter(|p| !p.number.is_empty()).collect();
        pads.sort_by(|a, b| by_name(&a.number, &b.number));
        pads.dedup_by(|a, b| a.number == b.number);
        if pads.is_empty() {
            return None;
        }
        let shown = if self.all_pins || pads.len() <= FEW {
            pads.len()
        } else {
            SHOWN
        };
        let mut on_net: HashMap<NetId, Rc<Vec<Arc<str>>>> = HashMap::new();
        let mut rows = vec![];
        for (k, pad) in pads[..shown].iter().enumerate() {
            let parts = on_net
                .entry(pad.net)
                .or_insert_with(|| Rc::new(parts_on(&design, pad.net, !drawn.is_empty())))
                .clone();
            let others: Vec<&str> = parts
                .iter()
                .map(|name| &**name)
                .filter(|name| *name != reference)
                .collect();
            rows.push(self.pin_row(k, pad, &others, cx));
        }
        if shown < pads.len() {
            let all = small_button("allpins", format!("Show all {}", pads.len()), &self.theme)
                .debug_selector(|| "all pins".into())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.all_pins = true;
                    cx.notify();
                }));
            rows.push(div().flex().pt(px(4.)).child(all).into_any_element());
        }
        Some(self.section("Pins", pads.len().to_string(), rows, window, cx))
    }

    fn pin_row(&self, k: usize, pad: &Pad, others: &[&str], cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let name = pad
            .function
            .as_deref()
            .filter(|name| **name != *pad.number)
            .map(unescape);
        let about = match name.filter(|name| !name.is_empty() && name != "~") {
            Some(name) => format!("Pin {}, {name}", pad.number),
            None => format!("Pin {}", pad.number),
        };
        let number = div()
            .id(("pin number", k))
            .flex_none()
            .min_w(px(26.))
            .pr(px(6.))
            .text_color(theme.ink3);
        let others = (pad.net != NetId::NONE && !others.is_empty()).then(|| {
            let all = tip(theme, others.join(", "), String::new());
            div()
                .id(("pin parts", k))
                .flex_none()
                .text_size(px(12.))
                .text_color(theme.ink3)
                .child(in_words(others))
                .tooltip(all)
        });
        div()
            .flex()
            .items_center()
            .min_h(px(25.))
            .child(
                number
                    .child(pad.number.to_string())
                    .tooltip(tip(theme, about, String::new())),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .pr(px(8.))
                    .child(self.net_link(("pin", k), pad.net, cx)),
            )
            .children(others)
            .into_any_element()
    }
}

/// The parts that a net reaches, in order, as the schematic has it when `is_drawn` and else as the board has it.
fn parts_on(design: &Design, net: NetId, is_drawn: bool) -> Vec<Arc<str>> {
    let named = design.board.nets.get(net.0 as usize).filter(|_| net != NetId::NONE);
    let Some(named) = named else { return vec![] };
    let mut parts: Vec<Arc<str>> = if is_drawn {
        let items = design
            .nets
            .named(&named.name)
            .map_or(&[][..], |net| design.nets.items(net));
        let of = |&(at, item): &(u32, Item)| {
            let Item::Pin(symbol, _) = item else { return None };
            let page = Page::new(&design.schematic, at as usize)?;
            let symbol = page.sheet().symbols.get(symbol as usize)?;
            Some(page.reference(symbol).into())
        };
        items.iter().filter_map(of).collect()
    } else {
        let pins = design.net(net).pins.iter();
        pins.filter_map(|(part, _)| Some(design.board.footprints.get(*part)?.reference().into()))
            .collect()
    };
    // Symbols that name a supply are no parts.
    parts.retain(|name| !name.is_empty() && !name.starts_with('#'));
    parts.sort_by(|a, b| by_name(a, b));
    parts.dedup();
    parts
}

/// Names one after the other, cut short where there are many.
fn in_words(names: &[&str]) -> String {
    if names.len() <= NAMED {
        return names.join(", ");
    }
    let named = NAMED - 1;
    format!("{} + {}", names[..named].join(", "), names.len() - named)
}

#[cfg(test)]
mod tests {
    use super::{in_words, parts_on};
    use crate::example;

    #[test]
    fn many_parts_are_counted() {
        assert_eq!(in_words(&["J1", "R2"]), "J1, R2");
        assert_eq!(in_words(&["D2", "D3", "U2"]), "D2, D3, U2");
        assert_eq!(in_words(&["C1", "C2", "C3", "U1"]), "C1, C2 + 2");
    }

    #[test]
    fn a_net_reaches_each_part_once() {
        let design = example::design();
        let (net, pins) = (design.facts.net_list.iter())
            .map(|net| (*net, &design.net(*net).pins))
            .max_by_key(|(_, pins)| pins.len())
            .unwrap();
        let mut parts: Vec<_> = pins.iter().map(|(part, _)| *part).collect();
        parts.sort_unstable();
        parts.dedup();
        assert_eq!(parts_on(&design, net, false).len(), parts.len());
    }
}
