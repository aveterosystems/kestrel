//! The page of test point checks: which are on, and how far apart probes need test points to be. KiCad has none of
//! them, so they are kept in the project's own file.

use ecad_edit::{Command, test_point_checks_fit};
use ecad_model::TestPointChecks;
use gpui::{Context, Div, IntoElement, ParentElement, Styled, TextAlign, Window, div, prelude::*, px};

use crate::{
    editing::{amount, typed::TypedBoxes, typed::new_box},
    figures,
    settings_window::{Group, Row, WIDE},
    widgets::tick,
    workspace::{Selection, Workspace},
};

/// What a box on the page is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Distance {
    Spacing,
    ToParts,
}

/// The boxes of the page.
#[derive(Default)]
pub(crate) struct TestingPage {
    pub(super) boxes: TypedBoxes<Distance>,
}

/// Which check a tick switches.
#[derive(Clone, Copy)]
enum Switch {
    EveryNet,
    Apart,
    ClearOfParts,
}

const CHECKS: [(Switch, &str, &str); 3] = [
    (Switch::EveryNet, "everynet", "Every net needs a test point"),
    (Switch::Apart, "apart", "Test point spacing"),
    (Switch::ClearOfParts, "clearofparts", "Test point clearance to parts"),
];

impl Switch {
    fn slot(self, checks: &mut TestPointChecks) -> &mut bool {
        match self {
            Self::EveryNet => &mut checks.every_net,
            Self::Apart => &mut checks.apart,
            Self::ClearOfParts => &mut checks.clear_of_parts,
        }
    }
}

impl Distance {
    fn name(self) -> &'static str {
        match self {
            Self::Spacing => "Spacing",
            Self::ToParts => "Distance to parts",
        }
    }

    /// Its name in the drawing.
    fn key(self) -> &'static str {
        match self {
            Self::Spacing => "Spacing",
            Self::ToParts => "ToParts",
        }
    }

    fn value(self, checks: &TestPointChecks) -> f64 {
        match self {
            Self::Spacing => checks.spacing as f64,
            Self::ToParts => checks.part_distance as f64,
        }
    }
}

impl Workspace {
    pub(super) fn testing_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let checks = self.design.board.test_points.clone();
        let mut rows = vec![];
        for (switch, key, name) in CHECKS {
            let on = *switch.slot(&mut (*checks).clone());
            let row = tick(key, name, on, &self.theme).debug_selector(move || key.into());
            let row = row.on_click(
                cx.listener(move |this, _, _, cx| this.change_test_points(cx, |checks| *switch.slot(checks) = !on)),
            );
            rows.push(Row::whole(name, row));
        }
        let mut boxes = vec![];
        for (distance, name) in [
            (Distance::Spacing, "Spacing, centre to centre"),
            (Distance::ToParts, "Test point to part"),
        ] {
            let now = self.unit().full(distance.value(&checks), 3);
            rows.push(Row::new(name, now).marks(distance.key(), cx));
            let field = self.testing_box(distance, window, cx);
            boxes.push((distance.key(), field.into_any_element()));
        }
        let theme = &self.theme;
        if let Some(why) = self.testing_page.boxes.first_wrong() {
            let why = div().text_color(theme.err).child(why.to_owned());
            rows.push(Row::whole("Test points", why));
        }
        let note = |words: String| div().pt(px(10.)).text_color(theme.ink3).child(words);
        let notes = [note(USUAL.into()), note(self.kept_beside_board())];
        let drawing = figures::test_points(&self.inks(), checks.spacing, checks.part_distance);
        let groups = vec![
            Group::new("Test points", rows).beside(drawing.with_boxes(WIDE, boxes)),
            Group::new("Method", notes.map(|note| Row::whole("Method", note)).into()),
        ];
        self.setting_lines("setup", groups)
    }

    fn testing_box(&mut self, distance: Distance, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let shown = self.unit().show(distance.value(&self.design.board.test_points), 3);
        let make = |window: &mut Window, cx: &mut Context<Self>| {
            let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
                this.testing_entered(distance, leaving, window, cx)
            };
            let state = new_box(distance.name().into(), entered, window, cx);
            state.update(cx, |state, cx| state.set_text_align(TextAlign::Right, cx));
            state
        };
        let theme = self.theme.clone();
        let about = (0, Selection::Nothing);
        self.testing_page
            .boxes
            .show(&distance, (shown, "–", about), make, &theme, window, cx)
            .h(px(23.))
            .px(px(7.))
            .rounded(px(6.))
            .debug_selector(move || format!("{distance:?}"))
    }

    /// Makes the change that was typed, or says why it cannot be done.
    fn testing_entered(&mut self, distance: Distance, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, _)) = self.testing_page.boxes.typed(&distance, cx) else {
            return;
        };
        let unit = self.unit();
        let fill = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let words = unit.show(distance.value(&this.design.board.test_points), 3);
            let about = (0, Selection::Nothing);
            this.testing_page.boxes.fill(&distance, words, about, window, cx);
        };
        if words == shown {
            return fill(self, window, cx);
        }
        let mut to = (*self.design.board.test_points).clone();
        let read = amount::length(&words, unit).map_err(str::to_owned).and_then(|length| {
            match distance {
                Distance::Spacing => to.spacing = length,
                Distance::ToParts => to.part_distance = length,
            }
            test_point_checks_fit(&to).map_err(str::to_owned)
        });
        match read {
            Ok(()) => {
                self.edit(&Command::TestPoints(to), cx);
                fill(self, window, cx);
            }
            Err(why) if leaving => {
                self.flash(format!("{why} {} wasn't changed.", distance.name()), cx);
                fill(self, window, cx);
            }
            Err(why) => self.testing_page.boxes.refuse(&distance, why),
        }
        cx.notify();
    }

    fn change_test_points(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut TestPointChecks)) {
        let mut to = (*self.design.board.test_points).clone();
        change(&mut to);
        self.edit(&Command::TestPoints(to), cx);
        cx.notify();
    }
}

const USUAL: &str = "Mark a part as a test point under Fabrication in its properties. The default spacing is 100 \
    mil, for standard bed-of-nails probes.";
