//! The choices for fanning out a part, in the popover that the command opens.

use ecad_model::{Board, ViaSpan};
use ecad_route::{Direction, Pattern};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};
use gpui_base::input::InputState;

use super::spans;
use crate::{
    widgets::{Seg, choice, field, heading, main_button, seg, tick},
    workspace::{Selection, Workspace},
};

const DIRECTIONS: [(Direction, &str); 2] = [(Direction::Outward, "Outward"), (Direction::Inward, "Inward")];
const PATTERNS: [(Pattern, &str); 2] = [(Pattern::DogBone, "Dog bone"), (Pattern::InPad, "In the pad")];
const SIZES: [(bool, &str); 2] = [(true, "Smallest"), (false, "Preferred")];

impl Workspace {
    pub(crate) fn fanout_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let chosen = self.fanning.choices;
        let board = self.editing.history().board().clone();
        let reference = match &self.selection {
            Selection::Parts(parts) => parts
                .first()
                .and_then(|&n| board.footprints.get(n))
                .map(|f| f.reference()),
            _ => None,
        };
        let pads = self.fanning.pads.get_or_insert_with(|| {
            cx.new(|cx| InputState::new(window, cx).placeholder("All connected pads, or e.g. A1 B2"))
        });
        let pads = field(&pads.clone(), &theme, window, cx);
        let direction = DIRECTIONS.iter().position(|(d, _)| *d == chosen.direction);
        let pattern = PATTERNS.iter().position(|(p, _)| *p == chosen.pattern);
        let size = SIZES.iter().position(|(s, _)| *s == chosen.smallest);
        let spans = spans(&board);
        let fan = main_button("fanout", "Fan out", &theme)
            .debug_selector(|| "fanout".into())
            .w_full()
            .mt(px(12.))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.fan_out_selected(cx);
            }));
        let mut rows = vec![
            heading(format!("Fan out {}", reference.unwrap_or("the part"))).into_any_element(),
            seg(
                "fanway",
                Seg::Wide,
                DIRECTIONS.map(|(_, n)| choice(n)).into(),
                direction,
                &theme,
                cx,
                |this, n, _, cx| {
                    this.fanning.choices.direction = DIRECTIONS[n].0;
                    cx.notify();
                },
            )
            .into_any_element(),
            heading("Via").into_any_element(),
            seg(
                "fanpattern",
                Seg::Wide,
                PATTERNS.map(|(_, n)| choice(n)).into(),
                pattern,
                &theme,
                cx,
                |this, n, _, cx| {
                    this.fanning.choices.pattern = PATTERNS[n].0;
                    cx.notify();
                },
            )
            .into_any_element(),
            div()
                .mt(px(6.))
                .child(seg(
                    "fansize",
                    Seg::Wide,
                    SIZES.map(|(_, n)| choice(n)).into(),
                    size,
                    &theme,
                    cx,
                    |this, n, _, cx| {
                        this.fanning.choices.smallest = SIZES[n].0;
                        cx.notify();
                    },
                ))
                .into_any_element(),
        ];
        if chosen.pattern == Pattern::InPad {
            const ASKS: &str = "Vias in pads have to be filled and capped (IPC-4761 type VII), an extra step in making \
                                the board.";
            let small = div().mt(px(6.)).text_size(px(12.)).text_color(theme.ink3);
            rows.push(small.child(ASKS).into_any_element());
        }
        if spans.len() > 1 {
            let names = spans.iter().map(|span| choice(span_name(&board, span))).collect();
            let on = Some(chosen.span.min(spans.len() - 1));
            let pick = |this: &mut Self, n, _: &mut Window, cx: &mut Context<Self>| {
                this.fanning.choices.span = n;
                cx.notify();
            };
            rows.push(
                div()
                    .mt(px(6.))
                    .child(seg("fanspan", Seg::Wide, names, on, &theme, cx, pick))
                    .into_any_element(),
            );
        }
        rows.push(heading("Pads").into_any_element());
        rows.push(pads.into_any_element());
        rows.push(heading("Escape on").into_any_element());
        rows.extend(self.escape_ticks(&board, cx));
        rows.push(fan.into_any_element());
        rows
    }

    /// A tick for each copper layer, from the top.
    fn escape_ticks(&self, board: &Board, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let chosen = self.fanning.choices.escape;
        let layers = self.design.facts.copper.iter().copied();
        let ticks = layers.filter_map(|layer| {
            let name = board.layers.get(layer.0 as usize)?.name.to_string();
            let on = chosen.contains(layer);
            let tick = tick(("fanescape", layer.0 as usize), name, on, &self.theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.fanning.choices.escape.0 ^= 1u128 << layer.0;
                    cx.notify();
                },
            ));
            Some(div().mt(px(4.)).flex().child(tick).into_any_element())
        });
        ticks.collect()
    }
}

/// Such as "Through", "F.Cu to In1.Cu" or "F.Cu to In1.Cu, micro".
pub(crate) fn span_name(board: &Board, span: &ViaSpan) -> String {
    if Some(*span) == board.through_span() {
        return "Through".into();
    }
    let name = |layer: ecad_model::LayerId| {
        board
            .layers
            .get(layer.0 as usize)
            .map_or("", |l| l.name.as_ref())
            .to_owned()
    };
    let both = format!("{} to {}", name(span.layers.0), name(span.layers.1));
    if span.is_micro { format!("{both}, micro") } else { both }
}
