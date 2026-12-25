//! The via spans beside the drawing of the board: a bar for each, from the copper it starts on to that it ends on.

use ecad_model::{LayerId, StackKind, ViaSpan};
use gpui::{Context, Div, InteractiveElement, Styled, div, prelude::*, px};

use super::{
    section::{LEAD, WIDE},
    sheets,
    spans::name_of_kind,
};
use crate::{widgets::tip, workspace::Workspace};

const BAR: f32 = 8.;
const GAP: f32 = 6.;

impl Workspace {
    /// The bars, and how much room they take beside the drawing.
    pub(super) fn span_bars(&self, heights: &[f32], cx: &mut Context<Self>) -> (Vec<gpui::Stateful<Div>>, f32) {
        let spans = self.spans();
        let lanes = lanes(&spans);
        let room = (lanes.iter().max().map_or(0, |last| last + 1) as f32 * (BAR + GAP) + 18.).max(LEAD);
        let bars = spans.into_iter().zip(lanes).enumerate();
        let bars = bars.filter_map(|(i, (span, lane))| {
            let (from, to) = (
                self.height_of_copper(span.layers.0, heights)?,
                self.height_of_copper(span.layers.1, heights)?,
            );
            let kind = self.design.board.kind_of_span(span);
            let about = format!("{}, {}", self.name_of_span(span), name_of_kind(kind).to_lowercase());
            let is_chosen = self.stack_page.span == Some(span);
            let bar = div()
                .id(("bar", i))
                .absolute()
                .left(px(WIDE + 8. + lane as f32 * (BAR + GAP)))
                .top(px(from))
                .w(px(BAR))
                .h(px((to - from).max(BAR)))
                .rounded(px(BAR / 2.))
                .cursor_pointer()
                .bg(self.ink_of_span(kind))
                .when(is_chosen, |s| {
                    s.top(px(from - 2.))
                        .left(px(WIDE + 6. + lane as f32 * (BAR + GAP)))
                        .w(px(BAR + 4.))
                        .h(px((to - from).max(BAR) + 4.))
                        .rounded(px(BAR / 2. + 2.))
                        .border_2()
                        .border_color(self.theme.ink)
                })
                .tooltip(tip(&self.theme, about, String::new()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.stack_page.span = Some(span);
                    cx.notify();
                }));
            Some(bar)
        });
        (bars.collect(), room)
    }

    /// How far down the drawing the middle of a copper layer is.
    fn height_of_copper(&self, layer: LayerId, heights: &[f32]) -> Option<f32> {
        let mut top = 0.;
        for ((_, sheet), high) in sheets(&self.design.board.stackup).zip(heights) {
            if sheet.kind == StackKind::Copper(layer) {
                return Some(top + high / 2.);
            }
            top += high;
        }
        None
    }
}

/// Which lane each is in, so that none covers another.
fn lanes(spans: &[ViaSpan]) -> Vec<usize> {
    let mut lanes: Vec<Vec<ViaSpan>> = vec![];
    let is_clear = |lane: &Vec<ViaSpan>, new: &ViaSpan| {
        lane.iter()
            .all(|old| old.layers.1 < new.layers.0 || new.layers.1 < old.layers.0)
    };
    let place = |span: &ViaSpan| {
        let free = lanes.iter().position(|lane| is_clear(lane, span));
        let at = free.unwrap_or(lanes.len());
        if at == lanes.len() {
            lanes.push(vec![]);
        }
        lanes[at].push(*span);
        at
    };
    spans.iter().map(place).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_that_would_touch_are_beside_each_other() {
        let span = |(from, to)| ViaSpan {
            layers: (LayerId(from), LayerId(to)),
            is_micro: false,
        };
        let spans = [(0, 7), (0, 1), (1, 2), (2, 5), (6, 7)].map(span);
        assert_eq!(lanes(&spans), [0, 1, 2, 1, 1]);
    }
}
