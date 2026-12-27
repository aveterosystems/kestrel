//! What stands over and between the rows of the two tables of findings: which are listed, running the checks, what
//! was not checked, and the heading of each kind.

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, MouseButton, MouseDownEvent, ParentElement, Role, Styled, Window,
    div, prelude::*, px,
};

use super::{Set, finding::Kind, marks::severity_mark};
use crate::{
    layout::TableTab,
    overlays::{MenuLine, OverlayContent},
    panels::tables::found::{Show, finding_of, is_heading},
    widgets::{button, chooser, icon_button, icons, link, opens, tip, turned, wash},
    workspace::Workspace,
};

impl Workspace {
    /// Which findings are listed, and a button that runs the checks or stops them.
    pub(crate) fn checks_head(&self, set: Set, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let checking = self.checks.of(set);
        let mut out = vec![];
        if checking.findings.is_some() {
            let shown = self.show_name(set, self.tables.show[set as usize]);
            let pick = chooser("shown", "Filter findings", shown, theme)
                .max_w(px(190.))
                .h(px(25.));
            let pick = opens(pick, cx, move |this, at, window, cx| {
                let list = this.show_menu(set);
                this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
            });
            out.push(pick.into_any_element());
        }
        if !self.can_check(set) {
            return out;
        }
        let id = match set {
            Set::Board => "drc",
            Set::Schematic => "erc",
        };
        let (name, icon, keys) = if checking.is_running() {
            ("Stop checking", icons::STOP, self.keys.text("stopchecks"))
        } else {
            ("Rerun checks", icons::RUN, self.keys.text(id))
        };
        let run = icon_button("runchecks", name, icon, true, theme)
            .tooltip(tip(theme, name, keys))
            .on_click(cx.listener(move |this, _, _, cx| this.run_or_stop(set, cx)));
        out.push(run.into_any_element());
        out
    }

    pub(super) fn run_or_stop(&mut self, set: Set, cx: &mut Context<Self>) {
        if self.checks.of(set).is_running() {
            self.stop_checks(cx);
        } else {
            self.run_checks(set, cx);
        }
    }

    fn show_name(&self, set: Set, show: Show) -> String {
        let Some(found) = &self.checks.of(set).findings else {
            return String::new();
        };
        let (name, count) = match show {
            Show::All => ("All", found.open()),
            Show::Errors => ("Errors", found.errors),
            Show::Warnings => ("Warnings", found.warnings),
            Show::Accepted => ("Accepted", found.accepted),
            Show::Kind(kind) => {
                let alike = found.kinds.iter().find(|k| k.kind == kind);
                (kind.title(), alike.map_or(0, |k| k.open))
            }
        };
        format!("{name} ({count})")
    }

    fn show_menu(&self, set: Set) -> Vec<Option<MenuLine>> {
        let now = self.tables.show[set as usize];
        let line = |show: Show| {
            let turn = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.list_findings(set, show, window, cx);
            };
            Some(MenuLine::new(self.show_name(set, show), turn).on(show == now))
        };
        let mut list = vec![line(Show::All), line(Show::Errors), line(Show::Warnings), None];
        let Some(found) = &self.checks.of(set).findings else {
            return list;
        };
        list.extend(found.kinds.iter().map(|k| line(Show::Kind(k.kind))));
        if !found.kinds.is_empty() && found.accepted > 0 {
            list.push(None);
        }
        if found.accepted > 0 {
            list.push(line(Show::Accepted));
        }
        list
    }

    /// Opens the table of a set with some of its findings.
    pub(crate) fn list_findings(&mut self, set: Set, show: Show, window: &mut Window, cx: &mut Context<Self>) {
        self.tables.show[set as usize] = show;
        self.filter_findings(set, String::new());
        self.show_table(set.tab(), window, cx);
    }

    /// Opens the table of a set with all that was not checked over it.
    pub(crate) fn list_missed(&mut self, set: Set, window: &mut Window, cx: &mut Context<Self>) {
        self.checks.all_missed = true;
        self.list_findings(set, Show::All, window, cx);
    }

    /// The table with a line over it when there is more to know than what its rows say.
    pub(crate) fn with_state(&self, set: Set, table: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .children(self.missed_lines(set, cx))
            .child(table)
            .into_any_element()
    }

    /// The state of the checks and what they left out: the first of it in one line, and all of it when asked for.
    fn missed_lines(&self, set: Set, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.checks_state(set).filter(|_| !self.checks.of(set).is_running());
        let missed = self.not_checked(set).into_iter().map(str::to_owned);
        let lines: Vec<String> = state.into_iter().chain(missed).collect();
        let first = lines.first()?.clone();
        let is_open = self.checks.all_missed;
        let turn = link("allmissed", if is_open { "Show less" } else { "Show all" }, &self.theme);
        let turn = turn.on_click(cx.listener(|this, _, _, cx| {
            this.checks.all_missed = !this.checks.all_missed;
            cx.notify();
        }));
        let words = div().flex_1().min_w_0();
        let words = match is_open {
            true => words.children(lines.into_iter().map(|line| div().child(line))),
            false => words.truncate().child(first),
        };
        Some(
            div()
                .id("missed")
                .flex_none()
                .max_h(px(120.))
                .overflow_y_scroll()
                .flex()
                .items_start()
                .gap(px(12.))
                .px(px(18.))
                .py(px(5.))
                .text_color(self.theme.ink2)
                .child(words)
                .child(turn)
                .into_any_element(),
        )
    }

    /// In place of the table while nothing has been found out yet.
    pub(crate) fn no_findings_yet(&self, set: Set, cx: &mut Context<Self>) -> AnyElement {
        let runs = self.checks.of(set).is_running();
        let words = self.checks_state(set).unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .px(px(18.))
            .py(px(10.))
            .text_color(self.theme.ink2)
            .child(words)
            .when(self.can_check(set), |s| {
                let name = if runs { "Stop" } else { "Run checks" };
                s.child(
                    button("runfirst", name, &self.theme)
                        .on_click(cx.listener(move |this, _, _, cx| this.run_or_stop(set, cx))),
                )
            })
            .into_any_element()
    }

    /// Over the findings of one kind. A click folds them away.
    pub(crate) fn heading_row(&self, tab: TableTab, row: u32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = &self.theme;
        let set = Set::of(tab)?;
        let findings = self.checks.of(set).findings.as_ref()?;
        let finding = findings.all.get(finding_of(row))?;
        let (kind, is_accepted) = (finding.kind, finding.is_accepted());
        let is_open = self.is_kind_open(set, kind);
        let count = self.tables.folding.count(kind);
        Some(
            div()
                .id(("kind", finding_of(row)))
                .role(Role::Row)
                .aria_expanded(is_open)
                .aria_label(format!("{}, {count}", kind.title()))
                .relative()
                .w_full()
                .h(px(self.row_height()))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(7.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|s| s)
                .child(wash(theme.raised, 8.))
                .child(
                    turned(icons::CARET, if is_open { 0. } else { -90. })
                        .size(px(14.))
                        .text_color(theme.ink3),
                )
                .child(severity_mark(finding.severity, theme))
                .child(
                    div()
                        .relative()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(kind.title()),
                )
                .child(div().relative().text_color(theme.ink3).child(count.to_string()))
                .on_click(cx.listener(move |this, _, _, cx| this.fold_kind(set, kind, cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        this.open_kind_menu(set, kind, is_accepted, e.position, window, cx);
                    }),
                )
                .into_any_element(),
        )
    }

    fn is_kind_open(&self, set: Set, kind: Kind) -> bool {
        self.tables
            .folding
            .is_open(kind, !self.tables.ask(set.tab()).is_empty())
    }

    pub(super) fn fold_kind(&mut self, set: Set, kind: Kind, cx: &mut Context<Self>) {
        self.tables.folding.turn(kind);
        self.fold_rows(set.tab());
        cx.notify();
    }

    /// The findings that go with the filter of the table, in its order. Those under folded headings count as well.
    pub(super) fn findings_in_order(&self, set: Set) -> Vec<usize> {
        if self.tables.lists(set.tab()) {
            let rows = self.tables.all_rows.iter().filter(|row| !is_heading(**row));
            return rows.map(|row| finding_of(*row)).collect();
        }
        let Some(found) = &self.checks.of(set).findings else {
            return vec![];
        };
        let show = self.tables.show[set as usize];
        let all = found.all.iter().enumerate();
        all.filter(|(_, f)| show.lets_through(f)).map(|(at, _)| at).collect()
    }

    /// Unfolds the kind of a finding and brings its row into view, if its table is open.
    pub(super) fn show_in_table(&mut self, set: Set, at: usize) {
        let findings = &self.checks.of(set).findings;
        let kind = findings.as_ref().and_then(|found| Some(found.all.get(at)?.kind));
        let Some(kind) = kind.filter(|_| self.tables.lists(set.tab())) else {
            return;
        };
        if !self.is_kind_open(set, kind) {
            self.tables.folding.turn(kind);
            self.fold_rows(set.tab());
        }
        if let Some(row) = self.tables.rows.iter().position(|row| *row == at as u32) {
            self.tables.reveal(row);
        }
    }
}
