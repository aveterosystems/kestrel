//! The page that says how bad each kind of finding is: an error, a warning, or not looked for at all.

use ecad_check::{drc, erc};
use ecad_model::Severity;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    checks::{Kind, Set},
    figures,
    panels::section::scroller,
    widgets::{Seg, choice, heading, link, seg},
    workspace::Workspace,
};

const SETS: [&str; 2] = ["Board", "Schematic"];

/// How bad a kind can be, by the names on the page. Nothing for a kind that is always as it is.
pub(crate) fn severities(kind: Kind) -> &'static [(Severity, &'static str)] {
    match kind {
        // Which kinds of pin meet says whether it is an error.
        Kind::Schematic(erc::Kind::PinToPin) => &[(Severity::Warning, "By pin types"), (Severity::Ignore, "Off")],
        Kind::Schematic(kind) if !kind.adjustable() => &[],
        _ => &[
            (Severity::Error, "Error"),
            (Severity::Warning, "Warning"),
            (Severity::Ignore, "Off"),
        ],
    }
}

impl Workspace {
    /// Whose severities the page shows. A project without a board or a schematic has only the checks of the other.
    pub(super) fn severities_shown(&self) -> Set {
        let mut sets = [self.checks.severities_of].into_iter().chain(Set::ALL);
        sets.find(|set| self.can_check(*set)).unwrap_or_default()
    }

    pub(super) fn severity_view(&mut self, cx: &mut Context<Self>) -> Div {
        let scroll = self.scroll("setup");
        let mut body: Vec<AnyElement> = vec![];
        let set = self.severities_shown();
        if Set::ALL.iter().all(|set| self.can_check(*set)) {
            let names = SETS.iter().map(|name| choice(*name)).collect();
            let show = |this: &mut Self, i: usize, _: &mut Window, cx: &mut Context<Self>| {
                this.checks.severities_of = Set::ALL[i];
                this.scroll("setup").set_offset(gpui::Point::default());
                cx.notify();
            };
            let sets = seg("checksOf", Seg::Plain, names, Some(set as usize), &self.theme, cx, show);
            body.push(div().flex().pt(px(4.)).child(sets).into_any_element());
        }
        let mut topic = |name, kinds: Vec<Kind>| {
            body.push(heading(name).into_any_element());
            body.extend(kinds.into_iter().map(|kind| self.severity_line(kind, cx)));
        };
        match set {
            Set::Board => drc::TOPICS
                .iter()
                .for_each(|(name, kinds)| topic(*name, kinds.iter().map(|k| Kind::Board(*k)).collect())),
            Set::Schematic => erc::TOPICS
                .iter()
                .for_each(|(name, kinds)| topic(*name, kinds.iter().map(|k| Kind::Schematic(*k)).collect())),
        }
        let page = div().id("page").pl(px(16.)).pr(px(24.)).pb(px(16.));
        scroller("setupPage", &scroll, page.child(div().max_w(px(620.)).children(body)))
    }

    fn severity_line(&self, kind: Kind, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let now = kind.severity_in(&self.check_settings(kind.set()));
        let choices = severities(kind);
        let on = choices.iter().position(|choice| choice.0 == now);
        let names = choices.iter().map(|(_, name)| choice(*name)).collect();
        let choices = seg(kind.key(), Seg::Plain, names, on, theme, cx, move |this, i, _, cx| {
            this.set_severity(kind, choices[i].0, cx);
        });
        let reset = (now != kind.usual_severity()).then(|| {
            link(
                gpui::SharedString::from(format!("usual {}", kind.key())),
                "Reset",
                theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.set_severity(kind, kind.usual_severity(), cx)))
        });
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(35.))
            .child(figures::check_mark(&self.inks(), figures::mark_of(kind)).show(30.))
            .child(div().flex_1().min_w_0().truncate().child(kind.title()))
            .children(reset)
            .child(div().debug_selector(move || kind.key().into()).child(choices))
            .into_any_element()
    }
}
