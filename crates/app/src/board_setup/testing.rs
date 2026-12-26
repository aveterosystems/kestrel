//! The page of test point checks: which are on, and how far apart probes need test points to be. KiCad has none of
//! them, so they are kept in the project's own file.

use ecad_edit::{Command, test_point_checks_fit};
use ecad_model::TestPointChecks;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, TextAlign, Window, div, prelude::*, px};

use crate::{
    editing::{amount, typed::TypedBoxes, typed::new_box},
    panels::section::scroller,
    widgets::{heading, tick},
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
    boxes: TypedBoxes<Distance>,
}

/// Which check a tick switches.
#[derive(Clone, Copy)]
enum Switch {
    EveryNet,
    Apart,
    ClearOfParts,
}

const CHECKS: [(Switch, &str, &str); 3] = [
    (Switch::EveryNet, "everynet", "Every net has a test point"),
    (Switch::Apart, "apart", "Test points are far enough apart"),
    (
        Switch::ClearOfParts,
        "clearofparts",
        "Test points are clear of other parts",
    ),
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

    fn value(self, checks: &TestPointChecks) -> f64 {
        match self {
            Self::Spacing => checks.spacing as f64,
            Self::ToParts => checks.part_distance as f64,
        }
    }
}

impl Workspace {
    pub(super) fn testing_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let scroll = self.scroll("setup");
        let theme = self.theme.clone();
        let checks = self.design.board.test_points.clone();
        let mut body: Vec<AnyElement> = vec![heading("What is checked").into_any_element()];
        for (switch, key, name) in CHECKS {
            let on = *switch.slot(&mut (*checks).clone());
            let row = tick(key, name, on, &theme).debug_selector(move || key.into());
            let row = row.on_click(
                cx.listener(move |this, _, _, cx| this.change_test_points(cx, |checks| *switch.slot(checks) = !on)),
            );
            body.push(row.into_any_element());
        }
        body.push(heading("Distances").into_any_element());
        for distance in [Distance::Spacing, Distance::ToParts] {
            let name = match distance {
                Distance::Spacing => format!("Between test points, middle to middle, in {}", self.unit().name()),
                Distance::ToParts => format!("From a test point to another part, in {}", self.unit().name()),
            };
            let field = self.testing_box(distance, window, cx).w(px(96.));
            let line = div().flex().items_center().justify_between().h(px(32.));
            body.push(line.child(name).child(field).into_any_element());
        }
        if let Some(why) = self.testing_page.boxes.first_wrong() {
            body.push(
                div()
                    .pt(px(10.))
                    .text_color(theme.err)
                    .child(why.to_owned())
                    .into_any_element(),
            );
        }
        let note = |text: String| div().pt(px(10.)).text_color(theme.ink3).child(text).into_any_element();
        body.push(note(USUAL.into()));
        body.push(note(self.kept_beside_board()));
        let page = div().id("page").pl(px(16.)).pr(px(24.)).pb(px(16.));
        scroller("setupPage", &scroll, page.child(div().max_w(px(460.)).children(body)))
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
                self.flash(format!("{why} {} stays as it was.", distance.name()), cx);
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

const USUAL: &str = "Mark test points on the parts that are probed, under Fabrication in their properties. The usual \
                     spacing is 100 mil, the pitch of the common bed-of-nails probe.";
