//! A small chart of voltage against time at the driver and at one receiver, with the moment on show.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Styled, Window, canvas, div, fill,
    point, px, size,
};

use ecad_sim::signals::Thresholds;

use crate::{
    simulate::signals::Course,
    theme::Theme,
    widgets::{line, write_from},
    workspace::Workspace,
};

/// Room for the figures at the left, above and below, in interface pixels.
const LEFT: f32 = 40.;
const RIGHT: f32 = 12.;
const ABOVE: f32 = 24.;
const BELOW: f32 = 20.;
const HIGH: f32 = 150.;
/// A threshold so many times the settled level would leave no room for the traces.
const HIGHEST_THRESHOLD: f32 = 3.;

struct Chart {
    course: Arc<Course>,
    /// The driver first, then the receiver: the pin, its name and its colour.
    traces: Vec<(usize, String, Hsla)>,
    seconds: f64,
    /// With IBIS models, the volts that the traces are shares of, and the receiver's Vinl and Vinh as such shares.
    volts: Option<(f64, Option<[f32; 2]>)>,
}

impl Workspace {
    pub(super) fn edge_chart(&self, course: &Arc<Course>) -> AnyElement {
        let running = &self.simulation.lines.running;
        let pins = [Some(course.wiring.driver), running.receiver().map(|r| r.0)];
        let traces = pins.into_iter().zip(self.trace_colours());
        let trace = |(pin, colour): (Option<usize>, Hsla)| Some((pin?, self.pin_name(pin?), colour));
        let receiver = running.receiver().map(|r| r.0);
        let volts = course.wiring.buffers.as_ref().map(|buffers| {
            let level = course.played.level();
            let model = buffers
                .pins
                .iter()
                .find(|b| Some(b.pin) == receiver && b.model.kind.receives());
            let shares = model.map(|b| {
                let at = Thresholds::of(&b.model, buffers.corner);
                [at.low, at.high].map(|v| (v / level) as f32)
            });
            (level, shares)
        });
        let chart = Chart {
            course: course.clone(),
            traces: traces.filter_map(trace).collect(),
            seconds: running.seconds,
            volts,
        };
        let theme = self.theme.clone();
        let drawn = canvas(|_, _, _| {}, move |b, (), window, cx| chart.draw(b, &theme, window, cx));
        div()
            .my(px(8.))
            .h(px(HIGH))
            .rounded(px(10.))
            .bg(self.theme.ground)
            .child(drawn.size_full())
            .into_any_element()
    }
}

impl Chart {
    /// The receiver's Vinl and Vinh as shares of the settled level, those that fit.
    fn thresholds(&self) -> impl Iterator<Item = (f32, &'static str)> {
        let shares = self.volts.and_then(|(_, shares)| shares).into_iter().flatten();
        let named = shares.zip(["Vinl", "Vinh"]);
        named.filter(|(share, _)| (0.0..=HIGHEST_THRESHOLD).contains(share))
    }

    /// The lowest and the highest voltage on show, in halves of the settled level.
    fn range(&self) -> [f32; 2] {
        let all = self.traces.iter().filter_map(|t| self.course.played.at_pin(t.0));
        let all = all.flat_map(|(trace, _)| trace);
        let thresholds = self.thresholds().map(|(share, _)| share);
        let all = all.copied().chain(thresholds);
        let [low, high] = all.fold([0_f32, 1.], |[low, high], v| [low.min(v), high.max(v)]);
        // A dip that is hardly there does not take room.
        [
            ((low + 0.05) * 2.).floor().min(0.) / 2.,
            ((high + 0.05) * 2.).ceil() / 2.,
        ]
    }

    fn draw(&self, b: Bounds<Pixels>, theme: &Theme, window: &mut Window, cx: &mut App) {
        let ([first, last], [low, high]) = (self.course.span(), self.range());
        let room = [
            f32::from(b.size.width) - LEFT - RIGHT,
            f32::from(b.size.height) - ABOVE - BELOW,
        ];
        let at = |seconds: f64, volts: f32| {
            let x = LEFT + ((seconds - first) / (last - first).max(f64::MIN_POSITIVE)) as f32 * room[0];
            b.origin + point(px(x), px(ABOVE + (1. - (volts - low) / (high - low)) * room[1]))
        };
        for half in (low * 2.) as i32..=(high * 2.) as i32 {
            let volts = half as f32 / 2.;
            let ink = if half == 2 { theme.ink3 } else { theme.line };
            line(&[at(first, volts), at(last, volts)], 1., ink, window);
            let label = at(first, volts) - point(px(6.), px(0.));
            let figure = match self.volts {
                Some((level, _)) => format!("{:.1} V", f64::from(volts) * level),
                None => format!("{:.0} %", volts * 100.),
            };
            write_from(&figure, label, true, 11., theme.ink3, window, cx);
        }
        self.times(&at, b, theme, window, cx);
        for (share, name) in self.thresholds() {
            // Dashed as the target of the decoupling chart is, so it isn't taken for a trace.
            let mut path = PathBuilder::stroke(px(1.)).dash_array(&[px(4.), px(3.)]);
            path.add_polygon(&[at(first, share), at(last, share)], false);
            if let Ok(path) = path.build() {
                window.paint_path(path, theme.ink3);
            }
            let label = at(last, share) - point(px(28.), px(8.));
            write_from(name, label, false, 11., theme.ink3, window, cx);
        }
        for (pin, _, colour) in &self.traces {
            let Some((trace, _)) = self.course.played.at_pin(*pin) else {
                continue;
            };
            let moments = trace.iter().enumerate();
            let moments = moments.map(|(i, volts)| (self.course.played.seconds(i as f64), *volts));
            let on_show = moments.take_while(|(seconds, _)| *seconds <= last);
            let points: Vec<_> = on_show.map(|(seconds, volts)| at(seconds, volts)).collect();
            line(&points, 1.8, *colour, window);
        }
        let now = self.seconds.clamp(first, last);
        line(&[at(now, low), at(now, high)], 1.2, theme.ink, window);
        self.names(b, theme, window, cx);
    }

    /// Round figures along the bottom, four to eight of them.
    fn times(
        &self,
        at: &impl Fn(f64, f32) -> gpui::Point<Pixels>,
        b: Bounds<Pixels>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) {
        let last = self.course.span()[1];
        let step = round_step(last);
        let below = b.bottom() - px(BELOW / 2.);
        let mut number = 0;
        while f64::from(number) * step < last * 0.94 {
            let seconds = f64::from(number) * step;
            let text = plain_time(seconds, step);
            let text = if number == 0 { "0 ns".to_owned() } else { text };
            let x = at(seconds, 0.).x;
            write_from(&text, point(x - px(3.), below), false, 11., theme.ink3, window, cx);
            number += 1;
        }
    }

    /// Which trace is which, each in its own colour, above the drawing.
    fn names(&self, b: Bounds<Pixels>, theme: &Theme, window: &mut Window, cx: &mut App) {
        let mut x = b.left() + px(LEFT);
        for (_, name, colour) in &self.traces {
            let y = b.top() + px(ABOVE / 2.);
            let sample = Bounds::new(point(x, y - px(1.)), size(px(12.), px(2.)));
            window.paint_quad(fill(sample, *colour));
            write_from(name, point(x + px(17.), y), false, 11., theme.ink2, window, cx);
            x += px(30. + name.chars().count() as f32 * 6.);
        }
    }
}

/// The step of 1, 2 or 5 that gives four to ten figures up to `last`.
fn round_step(last: f64) -> f64 {
    let decade = 10_f64.powf((last / 5.).max(1e-15).log10().floor());
    let steps = [1., 2., 5., 10.].map(|by| by * decade);
    steps.into_iter().find(|step| last / step <= 5.).unwrap_or(10. * decade)
}

fn plain_time(seconds: f64, step: f64) -> String {
    let places = (-(step * 1e9).log10() - 1e-9).ceil().max(0.) as usize;
    format!("{:.places$}", seconds * 1e9)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_round_and_neither_crowded_nor_few() {
        for (last, wanted) in [(4.6e-9, 1e-9), (0.9e-9, 0.2e-9), (23e-9, 5e-9), (2.2e-9, 0.5e-9)] {
            let step = round_step(last);
            assert!((step / wanted - 1.).abs() < 1e-9, "{last}: {step}");
        }
        assert_eq!(plain_time(1.5e-9, 0.5e-9), "1.5");
        assert_eq!(plain_time(3e-9, 1e-9), "3");
        assert_eq!(plain_time(0.25e-9, 0.05e-9), "0.25");
    }
}
