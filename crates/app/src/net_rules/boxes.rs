//! Rows of boxes for the figures of nets, and what is typed there. An empty box shows in grey what counts without it.

use std::sync::Arc;

use ecad_model::NetId;
use ecad_rules::Origin;
use gpui::{AnyElement, Context, Div, FontWeight, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use super::{
    figures::{FigureRow, NetFigure},
    rows::in_full,
    shown::{Shown, ShownFigure},
};
use crate::{
    editing::typed::new_box,
    widgets::{refusal, rows::INSET},
    workspace::Workspace,
};

/// How wide a box is that stands alone in its row.
const ALONE: f32 = 62.;

impl Workspace {
    /// The boxes of a row beside each other, each with who decides it while the nets do not, and what is wrong with
    /// what was typed beneath.
    pub(super) fn net_figures(
        &mut self,
        row: &'static FigureRow,
        nets: &[NetId],
        shown: &Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let cells: Vec<Div> = row
            .figures
            .iter()
            .map(|&figure| {
                let body = self.net_figure_box(figure, nets, shown.figure(figure), window, cx);
                let origin = self.origin_of(figure, shown.figure(figure));
                match row.figures {
                    [_] => {
                        let body = div().flex_none().w(px(ALONE)).child(body);
                        div().flex().items_center().gap(px(4.)).child(body).children(origin)
                    }
                    _ => {
                        let beneath = div().pl(px(INSET)).mt(px(-3.)).mb(px(1.));
                        // Into the room before the next one, or "Default" is cut off.
                        let beneath = beneath.mr(px(-6.));
                        div().child(body).children(origin.map(|origin| beneath.child(origin)))
                    }
                }
            })
            .collect();
        let wrong = row.figures.iter().find_map(|figure| self.net_rules.boxes.wrong(figure));
        let refused = refusal(wrong, &self.theme);
        let overruled = row
            .figures
            .iter()
            .find_map(|&figure| self.overruled(figure, shown.figure(figure)));
        let boxes = div()
            .flex()
            .gap(px(2.))
            .children(cells.into_iter().map(|cell| cell.flex_1().min_w_0()));
        let body = div().child(boxes).children(refused).children(overruled);
        let is_set = shown.is_set(row.name);
        let clear = is_set.then(|| self.clear_button(row.name, nets, |own| row.clear(own), cx));
        self.net_row(row.name, body, clear)
    }

    fn net_figure_box(
        &mut self,
        figure: NetFigure,
        nets: &[NetId],
        shown: &ShownFigure,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let unit = self.unit();
        let words = shown.own.flatten().map_or(String::new(), |own| figure.show(own, unit));
        let without = match (&shown.own, &shown.in_force) {
            (Some(_), Some(Some((value, _)))) => figure.show(*value, unit),
            (Some(_), Some(None)) if figure == NetFigure::Priority => "0".to_owned(),
            (Some(_), Some(None)) => "–".to_owned(),
            _ => "Mixed".to_owned(),
        };
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.net_figure_entered(figure, leaving, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(figure.title().into(), entered, window, cx);
        let theme = self.theme.clone();
        let is_own = !words.is_empty();
        let about = (self.editing.revision, self.names_of(nets));
        let what = (words, (without, ""), about);
        let boxes = &mut self.net_rules.boxes;
        boxes
            .show_in_row(&figure, what, make, &theme, window, cx)
            .pr(px(2.))
            .when(is_own, |s| s.font_weight(FontWeight::SEMIBOLD))
            .debug_selector(move || format!("net {figure:?}"))
    }

    fn names_of(&self, nets: &[NetId]) -> Vec<Arc<str>> {
        let all = &self.design.board.nets;
        nets.iter()
            .filter_map(|net| Some(all.get(net.0 as usize)?.name.clone()))
            .collect()
    }

    /// Who decides a figure that no net has for itself.
    fn origin_of(&self, figure: NetFigure, shown: &ShownFigure) -> Option<AnyElement> {
        let (_, origin) = shown.in_force.as_ref()?.as_ref()?;
        let is_open = shown.own == Some(None);
        is_open.then(|| self.origin_words(SharedString::from(format!("origin {figure:?}")), origin))
    }

    /// Says so when the nets have a figure of their own and something else decides all the same.
    fn overruled(&self, figure: NetFigure, shown: &ShownFigure) -> Option<Div> {
        shown.own.flatten()?;
        let (value, origin) = shown.in_force.as_ref()?.as_ref()?;
        let words = format!("{} decides: {}", in_full(origin), figure.show(*value, self.unit()));
        let line = div()
            .pl(px(INSET))
            .pb(px(4.))
            .text_size(px(12.))
            .text_color(self.theme.warn);
        (*origin != Origin::Net).then(|| line.child(words))
    }

    /// Makes the change that was typed, or says why it can't be made.
    fn net_figure_entered(&mut self, figure: NetFigure, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.net_rules.boxes.typed(&figure, cx) else {
            return;
        };
        cx.notify();
        // As in every box, what was being typed is dropped when something else has changed the board meanwhile.
        if words == shown || about.0 != self.editing.revision {
            return self.net_rules.boxes.fill(&figure, shown, about, window, cx);
        }
        let all = &self.design.board.nets;
        let place = |name: &Arc<str>| all.iter().position(|net| net.name == *name);
        let nets = about.1.iter().filter_map(place).map(|net| NetId(net as u32));
        let nets: Vec<NetId> = nets.collect();
        let read = figure.read(&words, self.unit()).map_err(str::to_owned);
        let done = read.and_then(|to| self.change_net_rules(&nets, |_, own| figure.give(own, to), cx));
        match done {
            Ok(()) => {
                let now = self
                    .shown_net_rules(&nets)
                    .ok()
                    .and_then(|shown| shown.figure(figure).own.flatten());
                let now = now.map_or(String::new(), |now| figure.show(now, self.unit()));
                let about = (self.editing.revision, about.1);
                self.net_rules.boxes.fill(&figure, now, about, window, cx);
            }
            Err(why) if leaving => {
                self.flash(format!("{why} {} wasn't changed.", figure.title()), cx);
                self.net_rules.boxes.fill(&figure, shown, about, window, cx);
            }
            Err(why) => self.net_rules.boxes.refuse(&figure, why),
        }
    }
}
