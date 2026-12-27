//! What an action couldn't do or asks to be looked at, in a list at the foot of the drawings. It stays until it is closed
//! or the next action starts, and a click on a line goes to its place on the board.

use std::time::Instant;

use ecad_actions::Place;
use ecad_model::{Point, Rect, mm};
use gpui::{AnyElement, Context, Div, Stateful, Window, div, prelude::*, px};

use crate::{
    checks::CLOSEST,
    widgets::{NOTE, floating, follows, icon_button, icons, press, wash},
    workspace::{View, Workspace},
};

pub(crate) struct Report {
    said: String,
    pub(crate) places: Vec<Place>,
    /// The line that was clicked last.
    chosen: Option<usize>,
    pub(crate) since: Instant,
    /// How many steps were done once it had landed. With fewer it is undone.
    depth: usize,
}

/// How high the list gets before it scrolls. Higher, it would cover the middle of the board, where it goes to a place.
const LIST: f32 = 96.;

impl Workspace {
    pub(crate) fn report(&mut self, said: String, places: Vec<Place>, cx: &mut Context<Self>) {
        self.toast = None;
        self.report = Some(Report {
            said,
            places,
            chosen: None,
            since: Instant::now(),
            depth: self.editing.history().depth(),
        });
        cx.notify();
    }

    /// The list, or nothing once what it is about has been undone.
    pub(crate) fn report_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let depth = self.editing.history().depth();
        self.report.take_if(|report| depth < report.depth);
        let scroll = self.scroll("report");
        let report = self.report.as_ref()?;
        let theme = &self.theme;
        let close = icon_button("closereport", "Close", icons::CLOSE, true, theme)
            .debug_selector(|| "closereport".into())
            .on_click(cx.listener(|this, _, _, cx| {
                this.report = None;
                cx.notify();
            }));
        let head = div()
            .flex()
            .gap(px(8.))
            .pl(px(8.))
            .child(div().flex_1().min_w_0().py(px(3.)).child(report.said.clone()))
            .child(close);
        let lines = report.places.iter().enumerate();
        let lines = lines.map(|(at, place)| self.report_line(at, place, report.chosen == Some(at), cx));
        let lines: Vec<AnyElement> = lines.collect();
        let list = div().id("reportlist").max_h(px(LIST)).overflow_y_scroll();
        let wide = f32::from(window.viewport_size().width).min(560.);
        Some(
            floating(theme, NOTE)
                .id("report")
                .debug_selector(|| "report".into())
                .occlude()
                .w(px(wide))
                .p(px(8.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(head)
                .child(follows(list, &scroll, div().children(lines))),
        )
    }

    fn report_line(&self, at: usize, place: &Place, is_chosen: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        press(("reportline", at), format!("Show {}", place.text), theme)
            .debug_selector(move || format!("reportline{at}"))
            .w_full()
            .px(px(8.))
            .py(px(3.))
            .rounded(px(6.))
            .when(is_chosen, |line| line.bg(theme.pick))
            .child(wash(theme.raised, 6.))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .text_color(if is_chosen { theme.ink } else { theme.ink2 })
                    .child(place.text.clone()),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.go_to_reported(at, cx)))
            .into_any_element()
    }

    /// Brings the place of a line into view, on its layer.
    pub(crate) fn go_to_reported(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(report) = &mut self.report else { return };
        let Some(place) = report.places.get(at).cloned() else {
            return;
        };
        report.chosen = Some(at);
        if matches!(self.view, View::Schematic | View::Simulate) {
            self.set_view(View::Board, cx);
        }
        self.split_in_3d = false;
        if let Some(copper) = place.layer.and_then(|layer| self.design.copper_at(layer)) {
            self.set_layer(copper, cx);
        }
        let by = Point::new(mm(1.5), mm(1.5));
        let area = Rect::around([place.at - by, place.at + by]);
        self.update_board(cx, |board| board.eye.look_into(area, CLOSEST));
        self.update_board_3d(cx, |solid| solid.eye.reveal(area));
        cx.notify();
    }
}
