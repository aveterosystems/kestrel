//! The page of board limits: the least that any copper, hole or edge may have, and whose figures they are. They are
//! saved in KiCad's project file.
//!
//! - this file: the page; `typing`: its boxes; `makers`: the menu of board makers

mod makers;
#[cfg(test)]
mod tests;
mod typing;

use ecad_edit::{MAKER_LIMITS_READ, MakerLimits};
use ecad_model::Limit;
use ecad_rules::limits_in_force;
use gpui::{AnyElement, Context, Div, Hsla, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px};

use super::grid::{Page, line};
use crate::{
    editing::typed::TypedBoxes,
    figures::{self, LIMITS_WIDE, LimitLengths},
    panels::section::scroller,
    widgets::link,
    workspace::Workspace,
};

/// The boxes of the page.
#[derive(Default)]
pub(crate) struct LimitsPage {
    boxes: TypedBoxes<Limit>,
}

impl Workspace {
    pub(super) fn limits_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let scroll = self.scroll("setup");
        let whose = MakerLimits::on(&self.design.board);
        let boxes = Limit::ALL.map(|limit| (limit.title(), self.limit_box(limit, window, cx).into_any_element()));
        let drawing = figures::limits(&self.inks(), &self.limit_lengths()).with_boxes(LIMITS_WIDE, boxes.into());
        let page = Page {
            theme: &self.theme,
            unit: self.unit(),
        };
        let mut titles = vec!["Smallest", page.unit.name()];
        titles.extend(whose.iter().map(|(maker, _)| maker.maker));
        let mut table = div().id("grid").role(Role::Grid);
        table = table.child(line(titles, 1).text_color(self.theme.ink3));
        let own = &self.design.board.limits;
        for limit in Limit::ALL {
            let is_own = limit.of(own).is_some();
            let figure = page.show(limit.of(own).or(usual(limit)));
            let ink = if is_own { self.theme.ink } else { self.theme.ink3 };
            let figure = div().text_color(ink).child(figure);
            let mut row = vec![limit.title().into_any_element(), figure.into_any_element()];
            if let Some((maker, others)) = &whose {
                let ink = if others.contains(&limit) {
                    self.theme.ink
                } else {
                    self.theme.ink3
                };
                let figure = page.show(limit.of(&maker.limits()));
                row.push(div().text_color(ink).child(figure).into_any_element());
            }
            let over = move |this: &mut Self, over: &bool, _: &mut Window, cx: &mut Context<Self>| {
                this.point_at_setting(limit.title(), *over, cx);
            };
            table = table.child(line(row, 1).id(limit.title()).on_hover(cx.listener(over)));
        }
        let both = div()
            .flex()
            .flex_wrap()
            .gap(px(16.))
            .pl(px(9.))
            .pt(px(8.))
            .child(drawing);
        let mut body = vec![both.child(table).into_any_element()];
        if let Some(why) = self.limits_page.boxes.first_wrong() {
            body.push(told(why.to_owned(), self.theme.err));
        }
        let makers = div().flex().px(px(9.)).pt(px(8.)).child(self.makers_button(cx));
        body.push(makers.into_any_element());
        body.extend(self.whose_limits(&page, whose));
        if Limit::ALL
            .iter()
            .any(|limit| limit.of(&self.design.board.limits).is_none())
        {
            body.push(page.note("Grey values aren't set, so KiCad's own count."));
        }
        let list = div().id("page").overflow_x_scroll().pl(px(16.)).pr(px(24.)).pb(px(16.));
        scroller("setupPage", &scroll, list.children(body))
    }

    fn limit_lengths(&self) -> LimitLengths {
        let of = |limit: Limit| limit.of(&self.design.board.limits).or(usual(limit)).unwrap_or(0);
        LimitLengths {
            clearance: of(Limit::Clearance),
            track: of(Limit::TrackWidth),
            via: of(Limit::ViaSize),
            ring: of(Limit::AnnularRing),
            hole: of(Limit::Hole),
            hole_to_hole: of(Limit::HoleToHole),
            hole_to_copper: of(Limit::HoleToCopper),
            edge: of(Limit::CopperToEdge),
        }
    }

    /// Whose figures they are, what has been changed since, and where they are from.
    fn whose_limits(&self, page: &Page<'_>, whose: Option<(&'static MakerLimits, Vec<Limit>)>) -> Vec<AnyElement> {
        let Some((maker, others)) = whose else {
            return vec![page.note("Take the limits of your board maker, or type your own.")];
        };
        let mut lines = vec![page.note(format!("From: {}, usual service, {}", maker.name, maker.about()))];
        if !others.is_empty() {
            let others: Vec<&str> = others.iter().map(|limit| limit.title()).collect();
            lines.push(page.note(format!("Changed: {}", others.join(", "))));
        }
        if !maker.is_for(&self.design.board) {
            let why = "This board has other layers or copper. Choose the maker again.";
            lines.push(told(why.into(), self.theme.warn));
        }
        if !maker.note.is_empty() {
            lines.push(page.note(maker.note));
        }
        let mut sources = div().flex().flex_wrap().gap_x(px(10.)).px(px(9.)).pt(px(8.));
        sources = sources
            .text_color(self.theme.ink3)
            .child(format!("Read {MAKER_LIMITS_READ}:"));
        for (n, address) in maker.pages.iter().enumerate() {
            let site = address.split('/').nth(2).unwrap_or(address);
            let source = link(("source", n), site.trim_start_matches("www.").to_owned(), &self.theme);
            sources = sources.child(source.on_click(|_, _, cx| cx.open_url(address)));
        }
        lines.push(sources.into_any_element());
        lines
    }
}

fn told(why: String, ink: Hsla) -> AnyElement {
    div()
        .px(px(9.))
        .pt(px(8.))
        .text_color(ink)
        .child(why)
        .into_any_element()
}

/// What a limit is where the board has none of its own.
fn usual(limit: Limit) -> Option<ecad_model::Nm> {
    limit.of(&limits_in_force(&ecad_model::Limits::default()))
}
