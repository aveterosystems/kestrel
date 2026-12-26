//! The window: what to know first, which files, and where they go.

use ecad_model::Severity;
use gpui::{
    AnyElement, Context, Div, IntoElement, ParentElement, Role, Stateful, Styled, Window, div, prelude::*, px, relative,
};

use super::{Choices, Stage, Working, places::path_of, warnings::Warning};
use crate::{
    checks::{marks::severity_mark, standing::capital},
    overlays::{INSET, room_for_window},
    settings::home::from_home,
    widgets::{Seg, button, choice, follows, heading, main_button, seg, tick},
    workspace::Workspace,
};

/// What the user can have made, by what it is for. The endings are those of the files.
type Kind = (&'static str, &'static str, fn(&mut Choices) -> &mut bool);
const KINDS: [(&str, &[Kind]); 5] = [
    (
        "Before the files",
        &[("Check the board and schematic", "stop on errors", |c| {
            &mut c.check_first
        })],
    ),
    (
        "Make the board",
        &[
            ("Gerber X2 and drill files", "gbr, drl", |c| &mut c.board),
            ("IPC-2581", "xml", |c| &mut c.ipc2581),
            ("ODB++", "tgz", |c| &mut c.odb),
            ("Netlist for testing", "d356", |c| &mut c.test_netlist),
            ("Panel of several boards", "kicad_pcb", |c| &mut c.panel),
        ],
    ),
    (
        "Fit the parts",
        &[
            ("Bill of materials", "csv", |c| &mut c.parts),
            ("Pick and place", "csv, pos", |c| &mut c.positions),
        ],
    ),
    ("Fit the enclosure", &[("3D model", "step", |c| &mut c.step)]),
    (
        "Read and print",
        &[
            ("Schematic", "pdf", |c| &mut c.schematic_pdf),
            ("Board drawing", "pdf", |c| &mut c.board_pdf),
        ],
    ),
];

impl Workspace {
    pub(crate) fn export_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (wide, high) = room_for_window(window);
        let wide = wide.min(440.);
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
        let scroll = self.scroll("export");
        let body = follows(
            div()
                .id("exportBody")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                // As wide again as what shows where the keyboard is.
                .px(px(INSET)),
            &scroll,
            div().flex().flex_col().children(body),
        );
        let whole = self
            .window_frame("export", name, wide, cx)
            .max_h(px(high))
            .child(body)
            .child(foot);
        div().child(whole)
    }

    fn choosing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.list_parts();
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
        out.extend(self.output_sets(window, cx));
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
            .px(px(INSET));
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
        let checks = working
            .checking
            .as_ref()
            .map(|c| c.fraction())
            .filter(|&f| f < 1.0 && working.percent == 0);
        let words = match working.percent {
            _ if working.progress.is_stopped() => "Stopping…".to_owned(),
            _ if checks.is_some() => "Checking the design first…".to_owned(),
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
