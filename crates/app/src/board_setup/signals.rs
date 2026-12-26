//! The page of signal checks: which of them are on, for which net classes, and their limits. KiCad has none of them, so
//! they are kept in the project's own file.

use std::sync::Arc;

use ecad_edit::{Command, signal_checks_fit};
use ecad_model::SignalChecks;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, TextAlign, Window, div, prelude::*, px};

use crate::{
    design::project_file,
    editing::{amount, typed::TypedBoxes, typed::new_box},
    panels::section::scroller,
    settings::Unit,
    widgets::{heading, tick},
    workspace::{Selection, Workspace},
};

/// What a box on the page is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Figure {
    Distance,
    Limit,
    Rise,
}

/// The boxes of the page.
#[derive(Default)]
pub(crate) struct SignalsPage {
    boxes: TypedBoxes<Figure>,
}

const CHECKS: [(&str, &str); 3] = [
    ("gaps", "Tracks over a gap in their plane"),
    ("changes", "Layer changes with no return near"),
    ("crosstalk", "Crosstalk from nets beside them"),
];

const FIGURES: [Figure; 3] = [Figure::Distance, Figure::Limit, Figure::Rise];

impl Figure {
    fn name(self) -> &'static str {
        match self {
            Self::Distance => "Return distance",
            Self::Limit => "Most crosstalk",
            Self::Rise => "Fastest edge",
        }
    }

    /// Its line on the page, with the unit it is typed in.
    fn label(self, unit: Unit) -> String {
        match self {
            Self::Distance => format!("Return via or capacitor within, in {}", unit.name()),
            Self::Limit => "Most crosstalk, in %".into(),
            Self::Rise => "Fastest edge, in ps".into(),
        }
    }

    fn shown(self, checks: &SignalChecks, unit: Unit) -> String {
        match self {
            Self::Distance => unit.show(checks.return_distance as f64, 3),
            Self::Limit => plain(checks.crosstalk_limit * 100.),
            Self::Rise => plain(checks.rise_time * 1e12),
        }
    }

    /// The checks with what was typed in the box.
    fn read(self, typed: &str, checks: &SignalChecks, unit: Unit) -> Result<SignalChecks, String> {
        let mut to = checks.clone();
        match self {
            Self::Distance => to.return_distance = amount::length(typed, unit)?,
            Self::Limit => to.crosstalk_limit = amount::plain(typed.trim_end_matches(['%', ' ']))? / 100.,
            Self::Rise => to.rise_time = amount::plain(typed.trim_end_matches(['p', 's', ' ']))? * 1e-12,
        }
        signal_checks_fit(&to)?;
        Ok(to)
    }
}

impl Workspace {
    pub(super) fn signals_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let scroll = self.scroll("setup");
        let theme = self.theme.clone();
        let checks = self.design.board.signal_checks.clone();
        let mut body: Vec<AnyElement> = vec![heading("What is checked").into_any_element()];
        body.extend(
            CHECKS
                .iter()
                .map(|&(key, name)| self.check_tick(key, name, &checks, cx)),
        );
        body.push(heading("Net classes").into_any_element());
        body.extend(self.class_ticks(&checks, cx));
        body.push(heading("Limits").into_any_element());
        for figure in FIGURES {
            let name = figure.label(self.unit());
            let field = self.signal_box(figure, window, cx).w(px(96.));
            let line = div()
                .flex()
                .items_center()
                .justify_between()
                .h(px(32.))
                .child(name)
                .child(field);
            body.push(line.into_any_element());
        }
        let note = |text: String| div().pt(px(10.)).text_color(theme.ink3).child(text).into_any_element();
        if let Some(why) = self.signals_page.boxes.first_wrong() {
            body.push(
                div()
                    .pt(px(10.))
                    .text_color(theme.err)
                    .child(why.to_owned())
                    .into_any_element(),
            );
        }
        body.push(note(SOURCES.into()));
        body.push(note(self.kept_beside_board()));
        let page = div()
            .id("page")
            .pl(px(16.))
            .pr(px(24.))
            .pb(px(16.))
            .child(div().max_w(px(460.)).children(body));
        scroller("setupPage", &scroll, page)
    }

    fn check_tick(
        &self,
        key: &'static str,
        name: &'static str,
        checks: &SignalChecks,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = match key {
            "gaps" => checks.gaps,
            "changes" => checks.changes,
            _ => checks.crosstalk,
        };
        let row = tick(key, name, on, &self.theme).debug_selector(move || key.into());
        row.on_click(cx.listener(move |this, _, _, cx| {
            this.change_signal_checks(cx, |checks| match key {
                "gaps" => checks.gaps = !on,
                "changes" => checks.changes = !on,
                _ => checks.crosstalk = !on,
            })
        }))
        .into_any_element()
    }

    fn class_ticks(&self, checks: &SignalChecks, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut names: Vec<Arc<str>> = self
            .design
            .board
            .classes
            .iter()
            .map(|class| class.name.clone())
            .collect();
        if names.is_empty() {
            names.push("Default".into());
        }
        let rows = names.into_iter().enumerate().map(|(i, name)| {
            let on = checks.classes.contains(&name);
            let row = tick(("class", i), name.to_string(), on, &self.theme);
            let id = format!("class {name}");
            row.debug_selector(move || id.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let name = name.clone();
                    this.change_signal_checks(cx, |checks| match on {
                        true => checks.classes.retain(|one| *one != name),
                        false => checks.classes.push(name),
                    })
                }))
                .into_any_element()
        });
        let mut out: Vec<AnyElement> = rows.collect();
        let mostly_copper = "Nets that are mostly copper area, such as GND, are not checked.";
        out.push(
            div()
                .pt(px(4.))
                .text_color(self.theme.ink3)
                .child(mostly_copper)
                .into_any_element(),
        );
        out
    }

    fn signal_box(&mut self, figure: Figure, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let shown = figure.shown(&self.design.board.signal_checks, self.unit());
        let make = |window: &mut Window, cx: &mut Context<Self>| {
            let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
                this.signal_figure_entered(figure, leaving, window, cx)
            };
            let state = new_box(figure.name().into(), entered, window, cx);
            state.update(cx, |state, cx| state.set_text_align(TextAlign::Right, cx));
            state
        };
        let theme = self.theme.clone();
        let about = (0, Selection::Nothing);
        self.signals_page
            .boxes
            .show(&figure, (shown, "–", about), make, &theme, window, cx)
            .h(px(23.))
            .px(px(7.))
            .rounded(px(6.))
            .debug_selector(move || format!("{figure:?}"))
    }

    /// Makes the change that was typed, or says why it cannot be done.
    fn signal_figure_entered(&mut self, figure: Figure, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, _)) = self.signals_page.boxes.typed(&figure, cx) else {
            return;
        };
        let checks = self.design.board.signal_checks.clone();
        let unit = self.unit();
        let fill = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let words = figure.shown(&this.design.board.signal_checks, unit);
            this.signals_page
                .boxes
                .fill(&figure, words, (0, Selection::Nothing), window, cx);
        };
        if words == shown {
            return fill(self, window, cx);
        }
        match figure.read(&words, &checks, unit) {
            Ok(to) => {
                self.edit(&Command::SignalChecks(to), cx);
                fill(self, window, cx);
            }
            Err(why) if leaving => {
                self.flash(format!("{why} {} stays as it was.", figure.name()), cx);
                fill(self, window, cx);
            }
            Err(why) => self.signals_page.boxes.refuse(&figure, why),
        }
        cx.notify();
    }

    fn change_signal_checks(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut SignalChecks)) {
        let mut to = (*self.design.board.signal_checks).clone();
        change(&mut to);
        self.edit(&Command::SignalChecks(to), cx);
        cx.notify();
    }

    /// That KiCad lacks the checks of a page, and the file they are kept in.
    pub(super) fn kept_beside_board(&self) -> String {
        let file = self.design.file.as_ref().map(|file| project_file::beside(&file.path));
        let name = file.as_ref().and_then(|file| file.file_name());
        let place = name.map_or(String::new(), |name| {
            format!(
                " These settings are kept in {} beside the board.",
                name.to_string_lossy()
            )
        });
        format!("KiCad has no such checks, so a board behaves as in KiCad until one is switched on.{place}")
    }
}

const SOURCES: &str = "The usual figures are 200 mil, which Texas Instruments asks for between stitching and signal vias, \
                       1 %, which Intel asks for on fast links, and 50 ps, the fastest edge of PCI Express at 2.5 GT/s.";

/// A figure as it is typed, without needless noughts.
fn plain(v: f64) -> String {
    ((v * 1000.).round() / 1000.).to_string()
}
