//! The Versions panel: every version, and what the chosen one did to the board.

use std::sync::Arc;

use ecad_compare::versions::Revision;
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px,
};

use super::{
    list::version_line,
    look::{Look, lost_on},
};
use crate::{
    checks::Set,
    design::names::net_short,
    panels::section::scroller,
    theme::Theme,
    widgets::{button, rows::cells},
    workspace::Workspace,
};

/// How wide a column of figures is.
const FIGURE: f32 = 54.;
/// How many supply nets are listed. Those that lose the most come first.
const NETS: usize = 3;

/// Something a version is measured by. Less is better for all of them.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Measured<'a> {
    Errors,
    Warnings,
    /// The voltage lost on a net.
    Lost(&'a str),
}

impl Workspace {
    pub(crate) fn versions_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.versions.list.is_none() && self.versions.listing.is_none() {
            self.list_versions(cx);
        }
        self.look_into_versions(cx);
        let theme = self.theme.clone();
        let scroll = self.scroll("versions");
        let list = self.versions.list.clone();
        let mut body = div().flex().flex_col().px(px(14.)).pb(px(12.));
        let save = button("newversion", "Save a version…", &theme)
            .w_full()
            .on_click(cx.listener(|this, _, window, cx| this.ask_for_version(None, window, cx)));
        match list.as_deref() {
            None => body = body.child(remark("Reading git history…", &theme)),
            Some(list) if list.is_empty() => {
                let words = if self.file.is_some() {
                    "No versions yet."
                } else {
                    "No project open."
                };
                body = body.child(remark(words, &theme));
                body = body.when(self.file.is_some(), |s| s.child(save));
            }
            Some(list) => {
                body = body
                    .children(self.drop_chart(list))
                    .child(save)
                    .child(self.version_lines(list, cx))
                    .child(self.about_version(list, window, cx));
            }
        }
        scroller("versions", &scroll, body).into_any_element()
    }

    fn version_lines(&self, list: &[Revision], cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.chosen_version();
        let line = |(at, version): (usize, &Revision)| {
            let id = version.id.clone();
            version_line(at, version, at == chosen, &self.theme).on_click(cx.listener(move |this, _, _, cx| {
                this.versions.chosen = Some(id.clone());
                cx.notify();
            }))
        };
        // The rows reach past the words above, so that all words begin below each other.
        div()
            .id("versions list")
            .role(Role::List)
            .aria_label("Versions")
            .flex()
            .flex_col()
            .gap(px(2.))
            .mx(px(-9.))
            .my(px(8.))
            .max_h(px(238.))
            .overflow_y_scroll()
            .children(list.iter().enumerate().map(line))
            .into_any_element()
    }

    /// What the chosen version changed, and what can be done with it.
    fn about_version(&self, list: &[Revision], _: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let at = self.chosen_version();
        let Some(version) = list.get(at) else { return div() };
        let known = |at: usize| self.versions.looks.get(&list.get(at)?.id);
        let mut out = div()
            .pt(px(10.))
            .border_t_1()
            .border_color(theme.line)
            .child(div().font_weight(FontWeight::SEMIBOLD).child("What it changed"));
        out = match known(at) {
            None => out.child(remark("Checking and solving…", theme)),
            Some(Err(why)) => out.child(remark(why.clone(), theme)),
            Some(Ok(look)) => {
                let words = if look.changes.is_empty() {
                    "Settings only"
                } else {
                    &look.changes
                };
                let before = known(at + 1).and_then(|look| look.as_ref().ok());
                out.child(div().line_height(px(18.)).py(px(3.)).child(words.to_owned()))
                    .children(figures(before, |what| measure(look, what), theme))
            }
        };
        let picked = version.clone();
        let compare =
            button("compareversion", "Compare with now", theme).on_click(cx.listener(move |this, _, window, cx| {
                this.compare_with_version(picked.clone(), window, cx);
            }));
        let picked = version.clone();
        let back = button("bringback", "Bring back…", theme).on_click(cx.listener(move |this, _, window, cx| {
            this.ask_to_bring_back(picked.clone(), window, cx);
        }));
        let buttons = div().mt(px(10.)).flex().flex_wrap().gap(px(6.));
        // The newest is what there is, unless something has changed since, and then it is a way back as well.
        out.child(buttons.child(compare).child(back))
    }

    /// A figure of the design as it is now, where it is known and up to date.
    pub(super) fn figure_now(&self, what: Measured) -> Option<f64> {
        let found = || {
            let board = self.checks.of(Set::Board).findings.as_ref()?;
            (!self.is_out_of_date(Set::Board)).then_some(board)
        };
        match what {
            Measured::Errors => found().map(|found| found.errors as f64),
            Measured::Warnings => found().map(|found| found.warnings as f64),
            Measured::Lost(net) => lost_on(&self.versions.lost, net),
        }
    }
}

pub(super) fn measure(look: &Arc<Look>, what: Measured) -> Option<f64> {
    match what {
        Measured::Errors => look.found.map(|(errors, _)| errors as f64),
        Measured::Warnings => look.found.map(|(_, warnings)| warnings as f64),
        Measured::Lost(net) => lost_on(&look.lost, net),
    }
}

/// Before and after, for the board and for the nets the earlier one had loads on.
pub(super) fn figures(
    before: Option<&Arc<Look>>,
    after: impl Fn(Measured) -> Option<f64>,
    theme: &Theme,
) -> Vec<AnyElement> {
    let mut nets: Vec<&(String, f64)> = before.map(|look| look.lost.iter().collect()).unwrap_or_default();
    nets.sort_by(|a, b| b.1.total_cmp(&a.1));
    let nets = nets.into_iter().take(NETS).map(|(net, _)| Measured::Lost(net));
    let all = [Measured::Errors, Measured::Warnings].into_iter().chain(nets);
    let rows: Vec<AnyElement> = all
        .filter_map(|what| {
            let (before, after) = (before.and_then(|look| measure(look, what)), after(what));
            before.or(after)?;
            let (name, digits, times) = match what {
                Measured::Errors => ("Board errors".to_owned(), 0, 1.),
                Measured::Warnings => ("Board warnings".to_owned(), 0, 1.),
                Measured::Lost(net) => (format!("Drop {}, mV", net_short(net)), 1, 1e3),
            };
            let show = |figure: f64| format!("{:.digits$}", figure * times);
            let (was, is) = (before.map(show), after.map(show));
            // By what is shown, so that no figure is coloured for a change nobody can read.
            let ink = match (before, after) {
                (Some(before), Some(after)) if was != is && after < before => theme.ok,
                (Some(before), Some(after)) if was != is && after > before => theme.err,
                _ => theme.ink,
            };
            Some((name, was.unwrap_or_default(), is.unwrap_or_else(|| "–".to_owned()), ink))
        })
        .map(|(name, was, is, ink)| {
            let grey = div().truncate().text_color(theme.ink3);
            cells(vec![
                (0., grey.child(name).into_any_element()),
                (-FIGURE, div().child(was).into_any_element()),
                (-FIGURE, div().text_color(ink).child(is).into_any_element()),
            ])
            .into_any_element()
        })
        .collect();
    if rows.is_empty() {
        return rows;
    }
    let head = |words: &'static str| div().text_color(theme.ink3).child(words).into_any_element();
    let heads = cells(vec![
        (0., div().into_any_element()),
        (-FIGURE, head("Before")),
        (-FIGURE, head("After")),
    ]);
    std::iter::once(heads.into_any_element()).chain(rows).collect()
}

fn remark(words: impl Into<gpui::SharedString>, theme: &Theme) -> Div {
    div().py(px(6.)).text_color(theme.ink3).child(words.into())
}
