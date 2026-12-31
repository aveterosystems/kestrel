//! The length gauge: how long the net is with the track on its way, against the lengths that its rule allows.

use ecad_route::Gauge;
use gpui::{Div, FontWeight, ParentElement, Styled, div, prelude::*, px};

use crate::{
    widgets::{Marks, range_bar},
    workspace::Workspace,
};

/// Where the allowed lengths start and end on the bar.
const ALLOWED: [f64; 2] = [0.6, 0.8];

impl Workspace {
    pub(super) fn gauge_view(&self, gauge: &Gauge) -> Div {
        let theme = &self.theme;
        let show = |value: f64| match gauge.in_time {
            true => format!("{:.1} ps", value / 1e6),
            false => self.unit().full(value, 2),
        };
        let is_over = gauge
            .target
            .and_then(|target| target.most)
            .is_some_and(|most| gauge.now > most);
        let colour = match (gauge.is_met(), is_over) {
            (true, _) => theme.ok,
            (_, true) => theme.err,
            _ => theme.ink,
        };
        let now = div()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colour)
            .child(show(gauge.now));
        div()
            .debug_selector(|| "length gauge".to_owned())
            .pt(px(8.))
            .children(marks(gauge).map(|marks| range_bar(marks, theme)))
            .child(
                div()
                    .mt(px(8.))
                    .flex()
                    .justify_between()
                    .gap(px(8.))
                    .child(now)
                    .children(limits_in_words(gauge, show)),
            )
    }
}

/// What is allowed, and the aim where that is more than the limits say.
fn limits_in_words(gauge: &Gauge, show: impl Fn(f64) -> String) -> Option<String> {
    let target = gauge.target?;
    let limits = match (target.least, target.most) {
        (Some(least), Some(most)) => format!("{} to {}", show(least), show(most)),
        (Some(least), None) => format!("Min {}", show(least)),
        (None, Some(most)) => format!("Max {}", show(most)),
        (None, None) => format!("Target {}", show(target.aim)),
    };
    Some(limits)
}

/// Where everything stands on the bar. What is allowed always has the same stretch of it, however narrow it is, as that
/// is where the last bit of length counts. The end leaves some room behind the most and takes in the length as it is.
fn marks(gauge: &Gauge) -> Option<Marks> {
    let target = gauge.target?;
    let end = (target.most.unwrap_or(target.aim * 1.6) * 1.25).max(gauge.now).max(1.);
    let least = target
        .least
        .filter(|&least| least > 0.)
        .map(|least| (least, ALLOWED[0]));
    let most = target.most.map(|most| (most, ALLOWED[1]));
    let (from, to) = (least.unwrap_or((0., 0.)), most.unwrap_or((end, 1.)));
    let at = |length: f64| {
        let ((a, start), (b, stop)) = match length {
            _ if length < from.0 => ((0., 0.), from),
            _ if length <= to.0 => (from, to),
            _ => (to, (end, 1.)),
        };
        (start + (stop - start) * (length - a) / (b - a).max(1.)) as f32
    };
    Some(Marks {
        least: from.1 as f32,
        most: to.1 as f32,
        usual: at(target.aim),
        now: at(gauge.now),
        spread: None,
    })
}

#[cfg(test)]
mod tests {
    use ecad_route::Target;

    use super::*;

    fn gauge(now: f64, least: Option<f64>, aim: f64, most: Option<f64>) -> Gauge {
        Gauge {
            now,
            target: Some(Target { least, aim, most }),
            in_time: false,
        }
    }

    #[test]
    fn what_is_allowed_has_the_same_stretch_of_the_bar_however_narrow() {
        // In nanometres, as lengths are.
        let bar = |now: f64, least: Option<f64>, aim: f64, most: Option<f64>| {
            let nm = |mm: f64| mm * 1e6;
            let marks = marks(&gauge(nm(now), least.map(nm), nm(aim), most.map(nm))).unwrap();
            [marks.least, marks.usual, marks.most, marks.now].map(|at| (at * 1000.).round() / 1000.)
        };
        assert_eq!(bar(35.5, Some(35.), 36., Some(37.)), [0.6, 0.7, 0.8, 0.65]);
        assert_eq!(bar(17.5, Some(35.), 36., Some(37.)), [0.6, 0.7, 0.8, 0.3]);
        assert_eq!(bar(80., Some(35.), 36., Some(37.)), [0.6, 0.7, 0.8, 1.]);
        // With one limit only, the rest of the bar is allowed.
        assert_eq!(bar(5., Some(10.), 10., None), [0.6, 0.6, 1., 0.3]);
        assert_eq!(bar(10., None, 20., Some(20.)), [0., 0.8, 0.8, 0.4]);
        // One length and nothing else.
        assert_eq!(bar(10., Some(20.), 20., Some(20.))[1..], [0.6, 0.8, 0.3]);
    }

    #[test]
    fn limits_are_said_as_far_as_there_are_any() {
        let say = |least, most| limits_in_words(&gauge(1., least, 14., most), |v| v.to_string()).unwrap();
        assert_eq!(say(Some(12.), Some(16.)), "12 to 16");
        assert_eq!(say(Some(12.), None), "Min 12");
        assert_eq!(say(None, Some(16.)), "Max 16");
        assert_eq!(say(None, None), "Target 14");
    }
}
