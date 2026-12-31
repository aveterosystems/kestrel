//! What Monte Carlo and worst case found of each signal plotted: its value in every run at the
//! cursor, or at the end when there is none, as a histogram with its mean, standard deviation and
//! extremes. For AC the value is the gain in dB.

use ecad_spice::{
    Analysis, engineering,
    runs::{Histogram, histogram, spread, value_at},
};
use gpui::{
    AnyElement, App, Bounds, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, Styled,
    Window, canvas, div, fill, point, px, size,
};

use super::{Ran, Way, plot::Plot};
use crate::{
    theme::Theme,
    widgets::rows::{pairs, text},
    workspace::Workspace,
};

const HIGH: f32 = 64.;

impl Workspace {
    /// A histogram and figures for each signal plotted. `plots` give where the cursor reads.
    pub(super) fn circuit_spreads(&self, ran: &Ran, plots: &[Plot]) -> Vec<AnyElement> {
        let theme = &self.theme;
        let at = match (plots.first(), self.circuit.cursor) {
            (Some(plot), Some(cursor)) => Some(plot.read(cursor).0),
            (Some(plot), None) => Some(plot.read(1.).0),
            (None, _) => None,
        };
        let x_unit = plots.first().map_or("", |p| p.x_unit);
        let mut out = vec![];
        for (n, (name, signal, colour)) in self.chosen_signals(ran).into_iter().enumerate() {
            let (values, unit) = measured(ran, &name, at);
            let (Some(found), Some(counts)) = (spread(&values), histogram(&values)) else {
                continue;
            };
            let heading = match at {
                Some(x) => format!("{signal} at {}", engineering(x, x_unit)),
                None => signal.clone(),
            };
            let figure = |v: f64| text(engineering(v, unit));
            // The corners of worst case aren't a sample, so they have no mean or deviation to speak of.
            let sampled = ran.way == Way::MonteCarlo;
            let mut rows: Vec<(SharedString, AnyElement)> = match sampled {
                true => vec![
                    ("Mean".into(), figure(found.mean)),
                    ("σ".into(), figure(found.deviation)),
                ],
                false => vec![],
            };
            rows.extend([
                ("Lowest".into(), figure(found.lowest)),
                ("Highest".into(), figure(found.highest)),
                ("Runs".into(), text(found.count.to_string())),
            ]);
            out.push(
                div()
                    .pt(px(6.))
                    .text_color(theme.ink2)
                    .child(heading)
                    .into_any_element(),
            );
            out.push(bars(n, counts, colour, theme));
            out.push(pairs(theme, rows));
        }
        out
    }
}

/// Each run's value of the signal at `x`, or its only value, and the unit.
fn measured(ran: &Ran, name: &str, x: Option<f64>) -> (Vec<f64>, &'static str) {
    let is_ac = matches!(ran.analysis, Analysis::Ac { .. });
    let unit = match (is_ac, &ran.analysis) {
        (true, _) => "dB",
        (_, Analysis::Noise { .. }) => "V/√Hz",
        _ if ran
            .results()
            .vector(name)
            .is_some_and(|v| v.unit.starts_with("current")) =>
        {
            "A"
        }
        _ => "V",
    };
    let values = ran.found.runs.iter().map(|run| {
        let Some(vector) = run.vector(name) else {
            return f64::NAN;
        };
        let quantity: Vec<f64> = match is_ac {
            true => (0..vector.values.len()).map(|at| vector.decibels(at)).collect(),
            false => vector.values.clone(),
        };
        match x {
            Some(x) => value_at(&run.scale.values, &quantity, x),
            None => quantity.first().copied().unwrap_or(f64::NAN),
        }
    });
    (values.collect(), unit)
}

fn bars(id: usize, counts: Histogram, colour: Hsla, theme: &Theme) -> AnyElement {
    let ground = theme.ground;
    div()
        .id(("spread", id))
        .my(px(4.))
        .h(px(HIGH))
        .rounded(px(8.))
        .bg(ground)
        .child(
            canvas(
                |_, _, _| (),
                move |b, (), window, _: &mut App| draw(b, &counts, colour, window),
            )
            .size_full(),
        )
        .into_any_element()
}

fn draw(b: Bounds<Pixels>, counts: &Histogram, colour: Hsla, window: &mut Window) {
    let most = counts.counts.iter().copied().max().unwrap_or(1).max(1) as f32;
    let room = f32::from(b.size.width) - 16.;
    let wide = room / counts.counts.len() as f32;
    for (at, count) in counts.counts.iter().enumerate() {
        let tall = (f32::from(b.size.height) - 12.) * *count as f32 / most;
        let corner = b.origin + point(px(8. + wide * at as f32 + 1.), b.size.height - px(6. + tall));
        window.paint_quad(fill(
            Bounds::new(corner, size(px((wide - 2.).max(1.)), px(tall))),
            colour.opacity(0.75),
        ));
    }
}
