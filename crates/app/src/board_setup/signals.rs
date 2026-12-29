//! The page of signal checks: which of them are on, for which net classes, and their limits. KiCad has none of them, so
//! they are kept in the project's own file.

use std::sync::Arc;

use ecad_edit::{Command, signal_checks_fit};
use ecad_model::SignalChecks;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, TextAlign, Window, div, prelude::*, px};

use crate::{
    design::project_file,
    editing::{amount, typed::TypedBoxes, typed::new_box},
    figures,
    settings::Unit,
    settings_window::{Group, Row, WIDE},
    widgets::tick,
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
    ("gaps", "Tracks crossing a gap in their plane"),
    ("changes", "Layer changes without a nearby return path"),
    ("crosstalk", "Crosstalk from neighbouring nets"),
];

impl Figure {
    fn name(self) -> &'static str {
        match self {
            Self::Distance => "Return path distance",
            Self::Limit => "Max crosstalk",
            Self::Rise => "Fastest rise time",
        }
    }

    /// Its name in the drawings.
    fn key(self) -> &'static str {
        match self {
            Self::Distance => "Distance",
            Self::Limit => "Limit",
            Self::Rise => "Rise",
        }
    }

    /// Its line on the page.
    fn label(self) -> &'static str {
        match self {
            Self::Distance => "Max distance to return via or capacitor",
            Self::Limit => "Max crosstalk",
            Self::Rise => "Fastest rise time",
        }
    }

    fn with_unit(self, checks: &SignalChecks, unit: Unit) -> String {
        let shown = self.shown(checks, unit);
        match self {
            Self::Distance => format!("{shown} {}", unit.name()),
            Self::Limit => format!("{shown} %"),
            Self::Rise => format!("{shown} ps"),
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
        let checks = self.design.board.signal_checks.clone();
        let inks = self.inks();
        let [gaps, changes, crosstalk] = CHECKS.map(|(key, name)| {
            let tick = self.check_tick(key, name, &checks, cx);
            Row::whole(name, tick)
        });
        let classes = self.class_ticks(&checks, cx);
        let note = |words: String| div().pt(px(10.)).text_color(self.theme.ink3).child(words);
        let notes = [note(SOURCES.into()), note(self.kept_beside_board())];
        let classes = classes.into_iter().map(|tick| Row::whole("Net classes", tick));
        let groups = vec![
            Group::new("Net classes to check", classes.collect()),
            Group::new("Gaps in planes", vec![gaps]).drawn(figures::plane_gap(&inks, checks.gaps)),
            self.signal_group(
                ("Return path", vec![changes]),
                Figure::Distance,
                figures::layer_change(&inks, checks.return_distance),
                window,
                cx,
            ),
            self.signal_group(
                ("Crosstalk", vec![crosstalk]),
                Figure::Limit,
                figures::crosstalk(&inks, checks.crosstalk_limit),
                window,
                cx,
            ),
            self.signal_group(
                ("Rise time", vec![]),
                Figure::Rise,
                figures::rise_time(&inks, checks.rise_time),
                window,
                cx,
            ),
            Group::new("Method", notes.map(|note| Row::whole("Method", note)).into()),
        ];
        self.setting_lines("setup", groups)
    }

    /// What belongs to one figure, which is typed on its drawing.
    fn signal_group(
        &mut self,
        (name, mut rows): (&'static str, Vec<Row>),
        figure: Figure,
        drawing: figures::Figure,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Group {
        let field = self.signal_box(figure, window, cx).into_any_element();
        let now = figure.with_unit(&self.design.board.signal_checks, self.unit());
        rows.push(Row::new(figure.label(), now).marks(figure.key(), cx));
        if let Some(why) = self.signals_page.boxes.wrong(&figure) {
            let why = div().text_color(self.theme.err).child(why.to_owned());
            rows.push(Row::whole(name, why));
        }
        Group::new(name, rows).beside(drawing.with_boxes(WIDE, vec![(figure.key(), field)]))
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
        let mostly_copper = "Plane nets such as GND aren't checked.";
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
                self.flash(format!("{why} {} wasn't changed.", figure.name()), cx);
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
            format!(" Saved in {} next to the board.", name.to_string_lossy())
        });
        format!("These checks are off by default. KiCad doesn't have them.{place}")
    }
}

const SOURCES: &str = "Defaults: 200 mil from signal via to return via (Texas Instruments), 1 % crosstalk \
    (Intel), 50 ps rise time (PCI Express at 2.5 GT/s).";

/// A figure as it is typed, without needless noughts.
fn plain(v: f64) -> String {
    ((v * 1000.).round() / 1000.).to_string()
}
