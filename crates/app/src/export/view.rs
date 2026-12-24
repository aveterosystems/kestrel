//! The window: what to know first, which files, and where they go.

use std::path::Path;

use ecad_model::Severity;
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Role, Stateful, Styled, Window, div, prelude::*,
    px, relative,
};

use super::{Choices, Stage, Working, places::path_of, warnings::Warning};
use crate::{
    checks::{marks::severity_mark, standing::capital},
    widgets::{Seg, button, choice, follows, main_button, seg, tick},
    workspace::Workspace,
};

/// What the user can have made, by what it is for. The endings are those of the files.
type Kind = (&'static str, &'static str, fn(&mut Choices) -> &mut bool);
const KINDS: [(&str, &[Kind]); 2] = [
    (
        "Make the board",
        &[("Gerber X2 and drill files", "gbr, drl", |c| &mut c.board)],
    ),
    (
        "Fit the parts",
        &[
            ("Bill of materials", "csv", |c| &mut c.parts),
            ("Pick and place", "csv, pos", |c| &mut c.positions),
        ],
    ),
];

impl Workspace {
    pub(crate) fn export_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let screen = window.viewport_size();
        let high = f32::from(screen.height) - 40.;
        let wide = 440_f32.min(f32::from(screen.width) - 32.);
        let name = match self.export.stage {
            Stage::Done(_) => "Exported",
            Stage::Choosing | Stage::Working(_) => "Export",
        };
        let body = match self.export.stage {
            Stage::Choosing => self.choosing(window, cx),
            Stage::Working(_) => self.export_kinds(false, cx),
            Stage::Done(_) => self.outcome_body(cx),
        };
        let foot = self.export_foot(cx);
        let theme = self.theme.clone();
        let scroll = self.scroll("export");
        let title = div()
            .px(px(24.))
            .text_size(px(18.))
            .line_height(px(25.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(name);
        let body = follows(
            div()
                .id("exportBody")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                // As wide again as what shows where the keyboard is.
                .px(px(24.)),
            &scroll,
            div().flex().flex_col().children(body),
        );
        let whole = div()
            .id("export")
            .role(Role::Dialog)
            .aria_label(name)
            .debug_selector(|| "export".into())
            .w(px(wide))
            .max_h(px(high))
            .flex()
            .flex_col()
            .py(px(20.))
            .rounded(px(14.))
            .bg(theme.float)
            .shadow(theme.lift())
            .child(title)
            .child(body)
            .child(foot);
        div().child(whole)
    }

    fn choosing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![];
        if let Some(note) = self.export.note.clone() {
            out.push(self.warn_line(Severity::Error, note).into_any_element());
        }
        for (i, warning) in self.export_warnings().into_iter().enumerate() {
            out.push(self.warning_line(i, warning, cx).into_any_element());
        }
        if self.export.lists_unread {
            let lines = self
                .export
                .unread
                .iter()
                .map(|line| div().mt(px(3.)).child(capital(line)));
            let list = div().mt(px(4.)).pl(px(17.)).text_color(self.theme.ink3).children(lines);
            out.push(list.into_any_element());
        }
        out.extend(self.export_kinds(true, cx));
        out.push(self.export_place(cx));
        let more = self.more_choices(cx);
        let more = self.section("More choices", "", more, window, cx);
        // Its margins are those of the panels at the side.
        out.push(div().mx(px(-14.)).mt(px(8.)).child(more).into_any_element());
        out
    }

    fn warning_line(&self, i: usize, warning: Warning, cx: &mut Context<Self>) -> Div {
        self.warn_line(warning.severity, warning.words)
            .children(warning.lead.map(|(name, lead)| {
                button(("warning", i), name, &self.theme)
                    .debug_selector(|| format!("lead {name}"))
                    .on_click(cx.listener(move |this, _, window, cx| this.follow_lead(lead, window, cx)))
            }))
    }

    fn warn_line(&self, severity: Severity, words: String) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .mt(px(10.))
            .text_color(self.theme.ink2)
            .child(severity_mark(severity, &self.theme))
            .child(div().flex_1().min_w_0().pl(px(5.)).child(words))
    }

    /// The files to choose from, or while they are made only which ones were chosen.
    fn export_kinds(&self, can_change: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut choices = self.settings.export.clone();
        let mut out = vec![];
        for (name, kinds) in KINDS {
            out.push(heading(name).into_any_element());
            for (name, ending, choice) in kinds.iter().copied() {
                let on = *choice(&mut choices);
                let row = self.export_tick(name, ending, on, can_change, cx, move |choices, on| {
                    *choice(choices) = on;
                });
                out.push(row.into_any_element());
            }
        }
        out
    }

    /// A switch for one of the choices that are remembered.
    pub(super) fn export_tick(
        &self,
        name: &'static str,
        small: &'static str,
        on: bool,
        can_change: bool,
        cx: &mut Context<Self>,
        set: impl Fn(&mut Choices, bool) + 'static,
    ) -> Div {
        let theme = &self.theme;
        let switch = tick(name, name, on, theme).debug_selector(|| name.into());
        let switch = if can_change {
            switch.on_click(cx.listener(move |this, _, _, cx| this.choose(cx, |choices| set(choices, !on))))
        } else {
            switch.opacity(0.6)
        };
        div().relative().flex().child(switch).when(!small.is_empty(), |s| {
            let small = div().text_size(px(12.)).text_color(theme.ink3).child(small);
            // The switch at its right is 26 wide.
            s.child(
                div()
                    .absolute()
                    .right(px(35.))
                    .top_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(small),
            )
        })
    }

    /// Changes what is remembered for the next time.
    pub(super) fn choose(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Choices)) {
        change(&mut self.settings.export);
        self.export.note = None;
        self.save_settings_soon(cx);
        cx.notify();
    }

    fn export_place(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let is_zip = self.settings.export.zip;
        let place = match self.export_target() {
            Some(target) => from_home(path_of(&target)),
            None => "Choose where they go".to_owned(),
        };
        let kinds = seg(
            "exportAs",
            Seg::Wide,
            vec![choice("A folder"), choice("One zip file")],
            Some(usize::from(is_zip)),
            theme,
            cx,
            |this, i, _, cx| this.choose(cx, |choices| choices.zip = i == 1),
        );
        // The end of a path says more than its start.
        let path = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis_start()
            .text_color(theme.ink2)
            .child(place);
        let choose = button("exportPlace", "Choose", theme)
            .debug_selector(|| "choose place".into())
            .on_click(cx.listener(|this, _, window, cx| this.choose_target(window, cx)));
        div()
            .child(heading("Save as"))
            .child(kinds)
            .child(
                div()
                    .mt(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(path)
                    .child(choose),
            )
            .into_any_element()
    }

    /// The buttons, and how far the files are while they are made.
    fn export_foot(&self, cx: &mut Context<Self>) -> Div {
        let foot = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(6.))
            .mt(px(18.))
            .px(px(24.));
        match &self.export.stage {
            Stage::Choosing => {
                let cancel = button("exportCancel", "Cancel", &self.theme)
                    .debug_selector(|| "Cancel".into())
                    .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx)));
                foot.child(cancel).child(self.export_main_button("Export files", cx))
            }
            Stage::Working(working) => {
                let stop = button("exportStop", "Stop", &self.theme)
                    .debug_selector(|| "Stop".into())
                    .on_click(cx.listener(|this, _, _, cx| this.stop_export(cx)));
                foot.child(self.how_far(working)).child(stop)
            }
            Stage::Done(_) => foot
                .child(self.reveal_button(cx))
                .child(self.export_main_button("Done", cx)),
        }
    }

    fn export_main_button(&self, name: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        main_button("exportMain", name, &self.theme)
            .debug_selector(|| name.into())
            .on_click(cx.listener(|this, _, window, cx| this.export_main(window, cx)))
    }

    fn how_far(&self, working: &Working) -> Stateful<Div> {
        let theme = &self.theme;
        let words = match working.percent {
            _ if working.progress.is_stopped() => "Stopping…".to_owned(),
            100 => "Writing the files…".to_owned(),
            percent => format!("Making the files, {percent}%"),
        };
        let done = div()
            .h_full()
            .w(relative(working.percent as f32 / 100.))
            .rounded(px(2.))
            .bg(theme.act);
        div()
            .id("howFar")
            .role(Role::Status)
            .aria_label(words.clone())
            .flex_1()
            .pr(px(12.))
            .child(div().mb(px(5.)).text_color(theme.ink2).child(words))
            .child(div().h(px(4.)).rounded(px(2.)).bg(theme.line).child(done))
    }
}

pub(super) fn heading(name: &'static str) -> Div {
    div()
        .mt(px(12.))
        .mb(px(3.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(name)
}

/// A path as people write it, with `~` for their own folder.
pub(super) fn from_home(path: &Path) -> String {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty());
    match home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned)) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}
