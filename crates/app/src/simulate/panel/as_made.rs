//! A line on made boards: its impedance as a range against the target band, and what moves it most.

use ecad_sim::{
    Target,
    impedance::{Input, Range, Tolerances, Verdict},
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    simulate::{
        fields::figure_of,
        panel::{remark, signals::plain},
    },
    theme::Theme,
    widgets::{
        Marks, range_bar,
        rows::{pairs, row},
    },
    workspace::Workspace,
};

/// Room either side of what the bar has to hold, as a share of it.
const ROOM: f64 = 0.15;

impl Workspace {
    /// The range at the section, once it is known.
    pub(super) fn as_made_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.simulation.lines.look.as_ref()?;
        let made = look.made.as_ref()?;
        let theme = self.theme.clone();
        let target = self.simulation.lines.chosen.and_then(|s| self.target_of(s)).cloned();
        let ohms = |[low, high]: [f64; 2]| format!("{low:.1} to {high:.1} Ω");
        let z = &made.impedance;
        let most = z.costliest();
        let mut rows = vec![
            row("Range", ohms(z.likely())),
            row("Worst case", ohms(z.worst())),
            row(
                "Moves it most",
                format!("{}, ±{:.1} Ω", most.name(), z.effect(most).abs()),
            ),
            row("Delay", spread_in_words(&made.delay)),
        ];
        // Loss worked out at another frequency than the one now set would look new and be old.
        if made.hertz == self.simulation.setup.signals.hertz {
            rows.push(row("Loss", spread_in_words(&made.loss)));
        }
        let mut body = vec![];
        if let Some(target) = &target {
            body.push(
                div()
                    .mt(px(8.))
                    .mb(px(10.))
                    .child(bar(z, target, &theme))
                    .into_any_element(),
            );
            rows.push(("Made boards".into(), self.made_verdict(z, target).into_any_element()));
        }
        body.push(pairs(&theme, rows));
        body.push(remark(
            "Range holds 99 % of boards made to usual tolerances, with the solver's error. Sources under Method.",
            &theme,
        ));
        Some(self.section("As made", "At A", body, window, cx))
    }

    fn made_verdict(&self, z: &Range, target: &Target) -> gpui::Div {
        let band = format!("±{} %", plain(target.tolerance * 100.));
        let (good, why) = match z.against(target.ohms, target.tolerance) {
            Verdict::Within => (true, format!("all within {band}")),
            Verdict::Partly => (false, format!("some outside {band}")),
            Verdict::Outside => (false, format!("outside {band}")),
        };
        div()
            .flex()
            .gap(px(7.))
            .child(self.verdict(good))
            .child(div().text_color(self.theme.ink3).child(why))
    }
}

/// What the Method section says of the tolerances.
pub(super) fn tolerances_in_words(tolerances: &Tolerances) -> Vec<String> {
    let each = Input::ALL.map(|input| {
        let share = plain(tolerances.of(input) * 100.);
        format!("{} ±{share} %. {}.", input.name(), input.source())
    });
    let mut out = vec!["As made: each tolerance taken as three standard deviations, one input at a time.".to_owned()];
    out.extend(each);
    out
}

/// Half the likely range, as a share of the figure as drawn.
fn spread_in_words(range: &Range) -> String {
    let [low, high] = range.likely();
    format!("±{} %", figure_of((high - low) / 2. / range.drawn * 100.))
}

/// The target band in green, the range as made over it, and the figure as drawn.
fn bar(z: &Range, target: &Target, theme: &Theme) -> gpui::Div {
    let band = [
        target.ohms * (1. - target.tolerance),
        target.ohms * (1. + target.tolerance),
    ];
    let [low, high] = z.likely();
    let (from, to) = (low.min(band[0]), high.max(band[1]));
    let (from, to) = (from - (to - from) * ROOM, to + (to - from) * ROOM);
    let at = |ohms: f64| ((ohms - from) / (to - from).max(1e-9)) as f32;
    range_bar(
        Marks {
            least: at(band[0]),
            most: at(band[1]),
            usual: at(target.ohms),
            now: at(z.drawn),
            spread: Some([at(low), at(high)]),
        },
        theme,
    )
}
