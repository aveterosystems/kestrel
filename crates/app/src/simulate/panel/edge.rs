//! An edge that runs along the track: the player, the chart, and the figures at every pin that it gets to.

use ecad_sim::signals::{Reading, route::NoRoute};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    simulate::{
        panel::{remark, signals::seconds},
        signals::{Course, SECONDS, Signal, signal_name},
    },
    widgets::{
        icon_button, icons, link,
        rows::{cells, grey},
        slider,
    },
    workspace::Workspace,
};

/// How wide the columns with figures are.
const FIGURES: [f32; 4] = [-48., -50., -46., -42.];

const TOO_QUICK: &str = "Rise time under 25 ps. Not calculated for edges that fast.";

impl Workspace {
    pub(super) fn edge_section(&mut self, signal: Signal, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let body = match self.no_edge(signal) {
            Some(why) => vec![remark(why, &self.theme)],
            None => self.edge_rows(window, cx),
        };
        self.section("Edge along the track", "", body, window, cx)
    }

    /// Why no edge can be followed down this line, and what to do about it.
    fn no_edge(&self, signal: Signal) -> Option<String> {
        if signal.partner.is_some() {
            return Some("Not available for differential pairs yet. Both halves have to be solved together.".into());
        }
        let route = self.simulation.lines.found.as_ref()?.route.as_ref()?;
        let why = match (route, &self.simulation.lines.running.course) {
            (Err(why), _) | (_, Some(Err(why))) => *why,
            (Ok(route), _) if route.pins.is_empty() => return Some("No pads on this net.".into()),
            _ => return None,
        };
        Some(match why {
            NoRoute::Area => "Part of this net is a copper area. An edge can only be followed along tracks.".into(),
            NoRoute::NoReturn(length) => {
                let length = self.unit().full(length, 1);
                format!("{length} of track has no return path, so its impedance isn't known. Add a plane under it.")
            }
            NoRoute::TooQuick if !self.driver_has_model() => TOO_QUICK.into(),
            // The driver or its model can still be changed then, so only a word beside it says so.
            NoRoute::TooQuick | NoRoute::NoTrack | NoRoute::Stopped => return None,
        })
    }

    fn edge_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.simulation.lines.found.is_none() {
            return vec![remark("Calculating…", &self.theme)];
        }
        let mut out = vec![self.driver_rows(window, cx), self.ibis_rows(cx)];
        if self.driver().is_none() {
            out.push(remark("Choose the pin that drives.", &self.theme));
            return out;
        }
        let contradicts = self.simulation.lines.running.contradicts;
        out.extend(contradicts.map(|off| remark(contradiction(off), &self.theme)));
        match &self.simulation.lines.running.course {
            // The reason is above, and it isn't the speed.
            Some(Err(NoRoute::TooQuick)) if contradicts.is_some() => {}
            Some(Err(NoRoute::TooQuick)) => out.push(remark(TOO_QUICK, &self.theme)),
            None => out.push(remark("Calculating…", &self.theme)),
            Some(Err(_)) => out.push(remark("No track at the driver's pin.", &self.theme)),
            Some(Ok(course)) => {
                let course = course.clone();
                out.push(self.player(cx));
                out.push(self.edge_chart(&course));
                if course.verdicts.is_empty() {
                    out.extend(self.receivers(&course, cx));
                } else {
                    out.push(self.threshold_table(&course, cx));
                }
                out.extend(self.edge_doubts(&course));
                if self.driver_has_model() && contradicts.is_none() {
                    out.push(self.resistor_rows(cx));
                }
            }
        }
        out.push(self.ends_table(window, cx));
        out
    }

    fn player(&self, cx: &mut Context<Self>) -> AnyElement {
        let running = &self.simulation.lines.running;
        let (name, picture) = if running.is_playing() {
            ("Pause", icons::PAUSE)
        } else {
            ("Play", icons::RUN)
        };
        let play = icon_button("play edge", name, picture, true, &self.theme)
            .on_click(cx.listener(|this, _, _, cx| this.play_or_pause(cx)));
        let moment = slider(
            "moment",
            "Moment",
            running.share(),
            false,
            &self.theme,
            cx,
            |this, share, _, cx| this.go_to_moment(share, cx),
        );
        let time = div()
            .flex_none()
            .w(px(58.))
            .text_right()
            .child(format!("{:.2} ns", running.seconds * 1e9).replace('-', "−"));
        let close =
            link("close edge", "Clear", &self.theme).on_click(cx.listener(|this, _, _, cx| this.close_edge(cx)));
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .mt(px(6.))
            .child(play)
            .child(moment)
            .child(time)
            .when(running.on_board, |s| s.child(close))
            .into_any_element()
    }

    /// The figures at every pin that the edge gets to. A click draws one in the chart.
    fn receivers(&self, course: &Course, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = self.simulation.lines.running.receiver()?.0;
        let theme = &self.theme;
        let table = |name: AnyElement, figures: [AnyElement; 4]| {
            let columns = FIGURES.into_iter().zip(figures);
            cells([(0., name)].into_iter().chain(columns).collect())
        };
        let head = ["Over", "Under", "Delay", "Settled"].map(|title| grey(title, theme));
        let head = table(grey("Pin", theme), head);
        let line = |(pin, reading): (usize, Reading)| {
            let name = link(("receiver", pin), self.pin_name(pin), theme)
                .text_color(if pin == shown {
                    self.trace_colours()[1]
                } else {
                    theme.ink
                })
                .on_click(cx.listener(move |this, _, _, cx| this.choose_receiver(pin, cx)));
            let figure = |text: String| div().child(text).into_any_element();
            let settled = if course.played.is_quiet() {
                short(reading.settled)
            } else {
                "–".into()
            };
            let figures = [
                percent(reading.overshoot),
                percent(reading.undershoot),
                reading.delay.map_or("–".into(), short),
                settled,
            ];
            table(name.into_any_element(), figures.map(figure))
        };
        let lines: Vec<_> = course.receivers().map(line).collect();
        Some(div().mt(px(6.)).child(head).children(lines).into_any_element())
    }

    /// What the figures mean, and what they rest on that nobody has said.
    fn edge_doubts(&self, course: &Course) -> Vec<AnyElement> {
        let slower = slowed(f64::from(SECONDS) / (course.span()[1] - course.span()[0]));
        let mut words = vec![if course.wiring.buffers.is_some() {
            format!(
                "Times in ns from when the driver starts to switch. At: when it's past Vinh, or Vinl when falling, \
                    for good. Slowed {slower} times."
            )
        } else {
            format!(
                "Percentage of the settled level. Times in ns from the middle of the driver's edge. Settled: within \
                    10 % for good. Click a pin to chart it. Slowed {slower} times."
            )
        }];
        if course.wiring.buffers.is_some() {
            words.push("IBIS doesn't follow supply noise, which can move an edge (Ding et al., 2021).".into());
        }
        if !course.played.is_quiet() {
            words.push("Still ringing when the calculation stopped.".into());
        }
        if course.played.is_quiet() && course.settled() > course.span()[1] {
            let settled = seconds(course.settled());
            words.push(format!(
                "Rings on after the end of the chart. The last pin settles at {settled}."
            ));
        }
        if course.played.level() < 0.995 {
            let level = course.played.level() * 100.;
            words.push(format!(
                "The ends load the driver. Settles at {level:.0} % of its swing."
            ));
        }
        let assumed = course.route.lines.iter().flat_map(|l| &l.stretches);
        let assumed: f64 = assumed.filter(|s| s.is_assumed).map(|s| s.length()).sum();
        if assumed > 0. {
            let length = self.unit().full(assumed, 2);
            words.push(format!(
                "{length} has no return path. Impedance of the track next to it assumed."
            ));
        }
        let apart = (0..course.route.pins.len()).filter(|pin| !course.played.joined.contains(pin));
        let apart: Vec<String> = apart.map(|pin| self.pin_name(pin)).collect();
        if !apart.is_empty() {
            words.push(format!("Not connected to the driver: {}.", apart.join(", ")));
        }
        words.into_iter().map(|w| remark(w, &self.theme)).collect()
    }

    /// The overshoot of the edge on the board in one figure, and a sentence about it.
    pub(super) fn edge_heading(&self) -> Option<(String, String)> {
        let course = self.edge_on_board()?;
        let (pin, reading) = self.simulation.lines.running.receiver()?;
        let title = format!("{} overshoot at {}", percent(reading.overshoot), self.pin_name(pin));
        let name = signal_name(&self.design, self.simulation.lines.chosen?);
        let settles = if course.played.is_quiet() {
            format!("settles in {}", seconds(reading.settled))
        } else {
            "still ringing".into()
        };
        Some((title, format!("{name}, {settles}.")))
    }
}

/// What to say of a driver's model that is so far from its own waveforms.
fn contradiction(off: f64) -> String {
    let off = off * 100.;
    format!(
        "Don't rely on this edge. The driver's IBIS model contradicts itself: into its own test load it's {off:.0} % of \
            the swing off the file's waveform. Try another model or corner."
    )
}

/// Such as "25 %".
fn percent(share: f64) -> String {
    match share * 100. {
        v if v < 0.5 => "0 %".into(),
        v => format!("{v:.0} %"),
    }
}

/// Such as "3 billion" or "390 million".
fn slowed(times: f64) -> String {
    match times / 1e9 {
        billions if billions >= 1. => format!("{billions:.0} billion"),
        billions => format!("{:.0} million", billions * 1000.),
    }
}

/// Nanoseconds in a narrow column.
fn short(seconds: f64) -> String {
    format!("{:.2}", seconds * 1e9)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_much_an_edge_is_slowed_is_never_nought() {
        assert_eq!(slowed(3.2e9), "3 billion");
        assert_eq!(slowed(0.39e9), "390 million");
    }
}
