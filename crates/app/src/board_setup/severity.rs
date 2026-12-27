//! The page that says how bad each kind of finding is: an error, a warning, or not looked for at all.

use ecad_check::drc::{Kind, TOPICS};
use ecad_model::Severity;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::{
    panels::section::scroller,
    widgets::{Seg, choice, heading, link, seg},
    workspace::Workspace,
};

const CHOICES: [(Severity, &str); 3] = [
    (Severity::Error, "Error"),
    (Severity::Warning, "Warning"),
    (Severity::Ignore, "Off"),
];

impl Workspace {
    pub(super) fn severity_view(&mut self, cx: &mut Context<Self>) -> Div {
        let scroll = self.scroll("setup");
        let mut body: Vec<AnyElement> = vec![];
        for (topic, kinds) in TOPICS {
            body.push(heading(topic).into_any_element());
            body.extend(kinds.iter().map(|kind| self.severity_line(*kind, cx)));
        }
        let page = div().id("page").pl(px(16.)).pr(px(24.)).pb(px(16.));
        scroller("setupPage", &scroll, page.child(div().max_w(px(620.)).children(body)))
    }

    fn severity_line(&self, kind: Kind, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let now = kind.severity_in(&self.design.check_settings());
        let on = CHOICES.iter().position(|choice| choice.0 == now);
        let names = CHOICES.iter().map(|(_, name)| choice(*name)).collect();
        let choices = seg(kind.key(), Seg::Plain, names, on, theme, cx, move |this, i, _, cx| {
            this.set_severity(kind, CHOICES[i].0, cx);
        });
        let reset = (now != kind.usual_severity()).then(|| {
            link(("usual", kind as usize), "Reset", theme)
                .on_click(cx.listener(move |this, _, _, cx| this.set_severity(kind, kind.usual_severity(), cx)))
        });
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(35.))
            .child(div().flex_1().min_w_0().truncate().child(kind.title()))
            .children(reset)
            .child(div().debug_selector(move || kind.key().into()).child(choices))
            .into_any_element()
    }
}
