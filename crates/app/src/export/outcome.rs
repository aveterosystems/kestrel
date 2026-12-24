//! What was written: how many files and where, what to know about them, and each of them.

use ecad_model::{Point, Severity};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, div, prelude::*, px};

use super::{
    Stage,
    places::path_of,
    view::{from_home, heading},
    warnings::counted,
};
use crate::{
    checks::marks::severity_mark,
    widgets::{button, link},
    workspace::Workspace,
};

/// How many findings are listed before the user asks for all.
const FEW: usize = 6;

/// What the system calls its window of files.
const SHOW: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else if cfg!(windows) {
    "Show in Explorer"
} else {
    "Show the folder"
};

impl Workspace {
    pub(super) fn outcome_body(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Stage::Done(outcome) = &mut self.export.stage else {
            return vec![];
        };
        outcome.is_seen = true;
        let Stage::Done(outcome) = &self.export.stage else {
            return vec![];
        };
        let theme = &self.theme;
        let files = counted(outcome.report.files.len(), "file");
        let place = from_home(path_of(&outcome.target));
        let wrote = format!("Wrote {files} of {} to {place}.", outcome.design);
        let mut out = vec![div().mt(px(8.)).text_color(theme.ink2).child(wrote).into_any_element()];
        out.extend(self.outcome_findings(cx));
        out.push(heading("Files").into_any_element());
        out.extend(outcome.report.files.iter().map(|file| {
            let about = div().flex_1().min_w_0().truncate().text_color(theme.ink3);
            div()
                .flex()
                .gap(px(10.))
                .line_height(px(22.))
                .child(div().w(px(215.)).flex_none().truncate().child(file.name.clone()))
                .child(about.child(file.about.clone()))
                .child(
                    div()
                        .flex_none()
                        .text_color(theme.ink3)
                        .child(size_in_words(file.bytes)),
                )
                .into_any_element()
        }));
        out
    }

    /// What is not in the files as it was meant.
    fn outcome_findings(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Stage::Done(outcome) = &self.export.stage else {
            return vec![];
        };
        let findings = &outcome.report.findings;
        if findings.is_empty() {
            return vec![];
        }
        let shown = if self.export.lists_findings {
            findings.len()
        } else {
            FEW
        };
        let is_open = outcome.design == self.design.name;
        let mut out = vec![heading("Good to know").into_any_element()];
        out.extend(findings.iter().take(shown).enumerate().map(|(i, finding)| {
            let place = finding.at.filter(|_| is_open).map(|at| self.place_link(i, at, cx));
            div()
                .flex()
                .items_start()
                .gap(px(9.))
                .mt(px(4.))
                .text_color(self.theme.ink2)
                .child(div().mt(px(5.)).child(severity_mark(Severity::Warning, &self.theme)))
                .child(div().flex_1().min_w_0().child(format!("{finding}.")))
                .children(place)
                .into_any_element()
        }));
        if findings.len() > shown {
            let all = link("allFindings", format!("Show all {}", findings.len()), &self.theme);
            let all = all.on_click(cx.listener(|this, _, _, cx| {
                this.export.lists_findings = true;
                cx.notify();
            }));
            out.push(div().mt(px(4.)).pl(px(17.)).flex().child(all).into_any_element());
        }
        out
    }

    fn place_link(&self, i: usize, at: Point, cx: &mut Context<Self>) -> Stateful<Div> {
        link(("goTo", i), "Go to", &self.theme).on_click(cx.listener(move |this, _, window, cx| {
            this.close_overlay(window, cx);
            this.go_to_place(at, None, cx);
        }))
    }

    pub(super) fn reveal_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        button("exportShow", SHOW, &self.theme).on_click(cx.listener(|this, _, _, cx| {
            if let Stage::Done(outcome) = &this.export.stage {
                cx.reveal_path(path_of(&outcome.target));
            }
        }))
    }
}

fn size_in_words(bytes: usize) -> String {
    match bytes {
        0..1000 => format!("{bytes} B"),
        1000..1_000_000 => format!("{} kB", bytes / 1000),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}
