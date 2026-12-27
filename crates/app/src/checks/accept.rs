//! Accepting findings, saying why, and setting how bad each kind is.

use std::sync::Arc;

use ecad_check::TOLD_BY;
use ecad_edit::{CheckEdit, Command, Violation, schematic::Command as SheetCommand};
use ecad_model::{CheckSettings, Exclusion, Severity};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Pixels, Point, Styled, Window, div, prelude::*, px};

use super::{
    Set,
    finding::{Finding, Kind, Place},
};
use crate::{
    board_setup::{SetupPage, severities},
    editing::typed::new_box,
    overlays::MenuLine,
    widgets::{button, rows::named},
    workspace::Workspace,
};

impl Workspace {
    /// Which findings of a set are accepted, and how bad each kind is.
    pub(crate) fn check_settings(&self, set: Set) -> Arc<CheckSettings> {
        match set {
            Set::Board => self.design.check_settings(),
            Set::Schematic => self.design.schematic.check_settings.clone(),
        }
    }

    fn edit_checks(&mut self, set: Set, edit: CheckEdit, cx: &mut Context<Self>) {
        match set {
            Set::Board => {
                self.edit(&Command::Checks(edit), cx);
            }
            Set::Schematic => {
                self.draft(&SheetCommand::Checks(edit), cx);
            }
        }
    }

    /// Why a finding cannot be accepted, if it cannot.
    fn why_not_accepted(&self, set: Set, finding: &Finding) -> Option<&'static str> {
        let no_uuid = |can: bool| (!can).then_some("Can't be accepted: no UUID in the file. Save it in KiCad first.");
        match (set, finding.place) {
            _ if self.is_out_of_date(set) => Some("Can't accept while the checks run"),
            (Set::Schematic, _) => {
                let (file, of) = (self.design.schematic_file.as_ref()?, finding.on_sheet.as_ref()?);
                no_uuid(file.can_accept(&self.design.schematic, of))
            }
            (_, Place::Sheet { .. }) => Some("Can't be accepted: it isn't on the board"),
            (_, Place::Board { .. }) => {
                let told_by = &finding.items[..finding.items.len().min(TOLD_BY)];
                no_uuid(self.design.file.as_ref()?.can_accept(&self.design.board, told_by))
            }
        }
    }

    pub(super) fn accept(&mut self, set: Set, which: &[usize], cx: &mut Context<Self>) {
        let Some(found) = self.checks.of(set).findings.clone() else {
            return;
        };
        let open = which.iter().filter_map(|at| found.all.get(*at));
        let open = open.filter(|f| !f.is_accepted() && self.why_not_accepted(set, f).is_none());
        if set == Set::Schematic {
            let new: Vec<Exclusion> = open.filter_map(|finding| finding.on_sheet.clone()).collect();
            return self.edit_checks(set, CheckEdit::Accept(new), cx);
        }
        let violations: Vec<Violation> = open.filter_map(violation).collect();
        if !violations.is_empty() {
            self.edit(&Command::Accept(violations), cx);
        }
    }

    fn reopen(&mut self, set: Set, which: &[usize], cx: &mut Context<Self>) {
        let Some(found) = self.checks.of(set).findings.clone() else {
            return;
        };
        let mut gone: Vec<Exclusion> = Vec::new();
        for exclusion in which.iter().filter_map(|at| found.all.get(*at)?.accepted.as_ref()) {
            if !gone.contains(exclusion) {
                gone.push(exclusion.clone());
            }
        }
        if !gone.is_empty() {
            self.edit_checks(set, CheckEdit::Reopen(gone), cx);
        }
    }

    /// Sets how bad all findings of a kind are.
    pub(crate) fn set_severity(&mut self, kind: Kind, severity: Severity, cx: &mut Context<Self>) {
        let other = (severity != kind.usual_severity()).then_some(severity);
        self.edit_checks(kind.set(), CheckEdit::Severity(kind.key().into(), other), cx);
        cx.notify();
    }

    /// The menu of a right click on a finding, which it also chooses.
    pub(crate) fn open_finding_menu(
        &mut self,
        set: Set,
        at: usize,
        mouse: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.choose_finding(set, at, cx);
        let list = self.finding_menu(set, at);
        if !list.is_empty() {
            self.open_menu_at(list, mouse.x.into(), mouse.y.into(), window, cx);
        }
    }

    /// The menu of one on the heading over a kind.
    pub(super) fn open_kind_menu(
        &mut self,
        set: Set,
        kind: Kind,
        accepted: bool,
        mouse: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let list = self.kind_menu(set, kind, accepted);
        if !list.is_empty() {
            self.open_menu_at(list, mouse.x.into(), mouse.y.into(), window, cx);
        }
    }

    fn finding_menu(&self, set: Set, at: usize) -> Vec<Option<MenuLine>> {
        let found = self.checks.of(set).findings.as_ref();
        let Some(finding) = found.and_then(|found| found.all.get(at)) else {
            return vec![];
        };
        let mut list = match (self.why_not_accepted(set, finding), &finding.accepted) {
            (Some(why), _) => vec![Some(MenuLine::cannot(why))],
            (None, Some(_)) => vec![
                Some(MenuLine::new("Reopen", move |this, _, cx| this.reopen(set, &[at], cx))),
                Some(MenuLine::new("Change reason", |this, _, cx| {
                    this.checks.wants_reason = true;
                    cx.notify();
                })),
            ],
            (None, None) if finding.is_accepted() => {
                vec![Some(MenuLine::cannot("Accepted by a custom rule"))]
            }
            (None, None) => vec![
                Some(MenuLine::new("Accept", move |this, _, cx| this.accept(set, &[at], cx))),
                Some(MenuLine::new("Accept with a reason", move |this, _, cx| {
                    this.accept(set, &[at], cx);
                    this.checks.wants_reason = true;
                })),
            ],
        };
        list.push(None);
        list.extend(self.kind_menu(set, finding.kind, finding.is_accepted()));
        list
    }

    /// What there is to do with all of a kind.
    fn kind_menu(&self, set: Set, kind: Kind, accepted: bool) -> Vec<Option<MenuLine>> {
        let Some(found) = &self.checks.of(set).findings else {
            return vec![];
        };
        let alike = found.all.iter().enumerate().filter(|(_, f)| {
            let is_mine = f.kind == kind && f.is_accepted() == accepted && f.accepted.is_some() == accepted;
            is_mine && self.why_not_accepted(set, f).is_none()
        });
        let alike: Vec<usize> = alike.map(|(at, _)| at).collect();
        let mut list = vec![];
        let title = kind.title();
        if alike.len() > 1 {
            let name = if accepted { "Reopen" } else { "Accept" };
            let name = format!("{name} all {} of “{title}”", alike.len());
            list.push(Some(MenuLine::new(name, move |this, _, cx| match accepted {
                true => this.reopen(set, &alike, cx),
                false => this.accept(set, &alike, cx),
            })));
        }
        if !list.is_empty() {
            list.push(None);
        }
        let now = kind.severity_in(&self.check_settings(set));
        for (severity, name) in [
            (Severity::Error, format!("Show “{title}” as errors")),
            (Severity::Warning, format!("Show “{title}” as warnings")),
            (Severity::Ignore, format!("Turn off “{title}”")),
        ] {
            if severity != now && severities(kind).iter().any(|(other, _)| *other == severity) {
                let act = move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                    this.set_severity(kind, severity, cx);
                    if severity == Severity::Ignore {
                        this.flash(format!("{title} is off. Turn it on again in Check severity."), cx);
                    }
                };
                list.push(Some(MenuLine::new(name, act)));
            }
        }
        if severities(kind).is_empty() {
            list.pop();
            return list;
        }
        list.push(Some(MenuLine::new("Check severity", move |this, window, cx| {
            this.checks.severities_of = set;
            this.open_setup(Some(SetupPage::Severity), window, cx);
        })));
        list
    }

    /// What stands under the facts of the finding that is looked at: accepting it, or why it is accepted.
    pub(super) fn acceptance(
        &mut self,
        set: Set,
        at: usize,
        finding: &Finding,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let can_accept = !finding.is_accepted() && self.why_not_accepted(set, finding).is_none();
        let id = match &finding.accepted {
            Some(_) => "Reopen",
            None if can_accept => "Accept",
            None => return vec![],
        };
        let act = button(id, id, &self.theme).debug_selector(move || id.into());
        let act = act.on_click(cx.listener(move |this, _, _, cx| match id {
            "Accept" => this.accept(set, &[at], cx),
            _ => this.reopen(set, &[at], cx),
        }));
        let reason = finding.accepted.as_ref().map(|of| self.reason_box(set, of, window, cx));
        let reason = reason.map(|body| named(&self.theme, "Reason", body).into_any_element());
        let act = div().flex().pt(px(6.)).child(act).into_any_element();
        reason.into_iter().chain([act]).collect()
    }

    fn reason_box(&mut self, set: Set, exclusion: &Exclusion, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let entered = |this: &mut Self, _, window: &mut Window, cx: &mut Context<Self>| this.reason_entered(window, cx);
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box("Reason".into(), entered, window, cx);
        let theme = self.theme.clone();
        // The checks may still be on their way to tell of a new reason.
        let checks = self.check_settings(set);
        let now = checks.exclusions.iter().find(|e| e.accepts_same(exclusion));
        let now = now.unwrap_or(exclusion).clone();
        let shows = (now.comment.to_string(), ("None", ""), (set, now));
        let body = self.checks.reason.show_in_row(&(), shows, make, &theme, window, cx);
        if std::mem::take(&mut self.checks.wants_reason) {
            self.checks.reason.focus(&(), window, cx);
        }
        let row = div().flex_1().min_w_0().child(body);
        row.debug_selector(|| "box reason".into())
    }

    fn reason_entered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The one it was typed for, also when another finding has been chosen since.
        let Some((words, shown, (set, mut of))) = self.checks.reason.typed(&(), cx) else {
            return;
        };
        if words != shown {
            let why: Arc<str> = words.as_str().into();
            self.edit_checks(set, CheckEdit::Explain(of.clone(), why.clone()), cx);
            of.comment = why;
        }
        self.checks.reason.fill(&(), words, (set, of), window, cx);
        cx.notify();
    }
}

/// `None` for what no file can keep.
fn violation(finding: &Finding) -> Option<Violation> {
    let (Kind::Board(kind), Place::Board { at, layer }) = (finding.kind, finding.place) else {
        return None;
    };
    Some(Violation {
        kind: kind.key().into(),
        at,
        layer,
        items: finding.items.iter().take(TOLD_BY).copied().collect(),
    })
}
