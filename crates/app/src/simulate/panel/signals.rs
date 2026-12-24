//! A line held against its target, its length, delay and loss, and what its neighbour leaves on it.

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div, px};

use crate::{
    design::names::net_short,
    panels::properties::rows::{pairs, row, text},
    simulate::{
        Figure,
        fields::figure_of,
        panel::remark,
        signals::{Followed, Judged, Look, MOST_OUTSIDE, Signal, Travel, USUAL_TOLERANCE, signal_name},
    },
    workspace::Workspace,
};

impl Workspace {
    /// The impedance and whether it is good, or why there is none.
    pub(super) fn signal_heading(&self, cx: &mut Context<Self>) -> AnyElement {
        let lines = &self.simulation.lines;
        let Some(signal) = lines.chosen else {
            return self.heading(
                "Signals",
                "No net on this board has tracks that could be a line.",
                vec![],
            );
        };
        let name = signal_name(&self.design, signal);
        if let Some(problem) = lines.problems.first() {
            return self.heading(name, problem.text.clone(), vec![]);
        }
        if lines.found.is_none() {
            return self.heading(name, format!("{}…", lines.step.unwrap_or("Starting")), vec![]);
        }
        let judged = &lines.judged;
        let title = match judged.usual {
            Some(z) => format!("{z:.1} Ω"),
            None if judged.missing > 0. => "No return path".to_owned(),
            None => "No impedance".to_owned(),
        };
        let kind = if signal.partner.is_some() { ", differential" } else { "" };
        let about = format!("{name}{kind}. {}", self.signal_verdict(signal, judged));
        let mut buttons: Vec<Stateful<Div>> = vec![];
        if !self.board_3d.shown {
            buttons.push(self.command_button("d3", "See in 3D", cx));
        }
        self.heading(title, about, buttons)
    }

    /// Whether the line is as it should be, in a sentence.
    fn signal_verdict(&self, signal: Signal, judged: &Judged) -> String {
        if judged.missing > 0. {
            let length = self.unit().full(judged.missing, 2);
            return format!("{length} of its tracks have no copper that brings the current back.");
        }
        let Some(target) = self.target_of(signal) else {
            return "Half of its length is above this and half below.".into();
        };
        let wanted = format!("{} Ω ± {} %", target.ohms, plain(target.tolerance * 100.));
        match judged.usual {
            None => "None of it could be worked out.".into(),
            Some(_) => format!("{:.0} % of its length is within {wanted}.", within(judged)),
        }
    }

    pub(super) fn signal_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let lines = &self.simulation.lines;
        let (chosen, found) = (lines.chosen, lines.found.clone());
        let mut out = vec![];
        if let Some(signal) = chosen.filter(|_| lines.problems.is_empty()) {
            out.push(self.target_section(signal, window, cx));
            if let Some(found) = &found {
                out.extend(self.worst_places(window, cx));
                out.extend(self.cross_section(window, cx));
                out.push(self.travel_section(found, window, cx));
                out.extend(self.crosstalk_section(signal, window, cx));
            }
            out.push(self.width_section(signal, window, cx));
        }
        out.push(self.signal_list(window, cx));
        out.extend(found.and_then(|f| self.signal_method(&f, window, cx)));
        out
    }

    fn target_section(&mut self, signal: Signal, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let net = signal.net;
        let name = signal_name(&self.design, signal);
        let ohms = move |this: &Self| this.target_of(signal).map_or(String::new(), |t| plain(t.ohms));
        let ohms = self.figure_field(
            Figure::Target(net),
            format!("Target of {name} in ohms"),
            ohms,
            window,
            cx,
        );
        let mut rows = vec![("Target, Ω".into(), ohms.w(px(76.)).into_any_element())];
        if self.target_of(signal).is_some() {
            let share = move |this: &Self| {
                let share = this.target_of(signal).map_or(USUAL_TOLERANCE, |t| t.tolerance);
                plain(share * 100.)
            };
            let label = format!("Tolerance of {name} in per cent");
            let share = self.figure_field(Figure::Tolerance(net), label, share, window, cx);
            rows.push(("Within, %".into(), share.w(px(76.)).into_any_element()));
        }
        let judged = &self.simulation.lines.judged;
        if let Some([low, high]) = judged.range {
            rows.push(row("Range", format!("{low:.1} to {high:.1} Ω")));
        }
        let known = self.simulation.lines.found.is_some();
        if known && self.target_of(signal).is_some() {
            let why = match (judged.missing > 0., judged.usual) {
                (true, _) => "no return path".to_owned(),
                (_, None) => "no figure".to_owned(),
                _ => format!("{:.0} % within", within(judged)),
            };
            let verdict = div()
                .flex()
                .gap(px(7.))
                .child(self.verdict(judged.good()))
                .child(div().text_color(self.theme.ink3).child(why));
            rows.push(("Result".into(), verdict.into_any_element()));
        }
        let about = match self.target_of(signal) {
            None => {
                "Most single lines are made for 50 Ω, USB pairs for 90 Ω, and Ethernet, HDMI and PCI Express pairs \
                     for 100 or 85 Ω. The data sheet says."
                    .to_owned()
            }
            Some(_) => format!(
                "A line passes with a return path everywhere and at most {:.0} % of its length out of tolerance.",
                MOST_OUTSIDE * 100.
            ),
        };
        let body = vec![pairs(&self.theme, rows), remark(about, &self.theme)];
        self.section("Impedance", "", body, window, cx)
    }

    fn travel_section(&mut self, found: &Followed, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let hertz = self.simulation.setup.signals.hertz;
        let value = |this: &Self| plain(this.simulation.setup.signals.hertz / 1e9);
        let typed = self.figure_field(Figure::Hertz, "Frequency for the loss in gigahertz", value, window, cx);
        let unit = self.unit();
        let own = found.travel(found.signal.net, hertz);
        let way = |t: &Travel| format!("{}, {}", unit.full(t.length, 2), seconds(t.delay));
        let mut rows = match found.signal.partner {
            None => vec![
                row("Length", unit.full(own.length, 2)),
                row("Delay", seconds(own.delay)),
            ],
            Some(partner) => {
                let other = found.travel(partner, hertz);
                let apart = Travel {
                    length: (own.length - other.length).abs(),
                    delay: (own.delay - other.delay).abs(),
                    ..own
                };
                vec![
                    row("Positive", way(&own)),
                    row("Negative", way(&other)),
                    row("Difference", way(&apart)),
                ]
            }
        };
        rows.push(("At, GHz".into(), typed.w(px(76.)).into_any_element()));
        let each = if own.length > own.unknown {
            own.loss / (own.length - own.unknown) * 1e8
        } else {
            0.
        };
        rows.push(row(
            "Loss",
            format!("{} dB, {} dB in 100 mm", figure_of(own.loss), figure_of(each)),
        ));
        let mut body = vec![pairs(&self.theme, rows)];
        if own.unknown > 0. {
            let length = unit.full(own.unknown, 2);
            body.push(remark(
                format!("{length} has no impedance, so its delay and loss are not in here."),
                &self.theme,
            ));
        }
        body.push(remark(
            "All tracks of the net count, with their branches. Vias and pads do not.",
            &self.theme,
        ));
        self.section("Length, delay and loss", "", body, window, cx)
    }

    /// What a step on the nearest other track leaves on this line, at the cut.
    fn crosstalk_section(&mut self, signal: Signal, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.simulation.lines.look.as_ref()?;
        let cross = look.cross.as_ref()?;
        let theme = &self.theme;
        let body = match (cross.neighbour, look.answer.as_ref()) {
            (Some((loud, net, gap)), Some(_)) => {
                let rise = 0.35 / self.simulation.setup.signals.hertz;
                let noise = noise(look, loud)?;
                let share = |v: f64| match v.abs() * 100. {
                    v if v < 0.05 => "Under 0.1 %".to_owned(),
                    v => format!("{} %", figure_of(v)),
                };
                let mut rows = vec![
                    row("Neighbour", net_short(&self.full_net_name(net))),
                    row("Gap", self.unit().full(gap as f64, 3)),
                    row("Near end", share(noise.near)),
                    row("Far end", format!("{} each 10 mm", share(noise.far * 0.01 / rise))),
                ];
                if signal.partner.is_some() && cross.has_partner {
                    rows.push(row("On both alike", share(noise.alike)));
                }
                let edge = seconds(rise);
                let of = if signal.partner.is_some() && cross.has_partner {
                    "between the two tracks"
                } else {
                    "on this line"
                };
                let about = format!(
                    "Of a step on the neighbour, {of}, where the line is cut. For the far end the step takes {edge}, \
                     which goes with the frequency above."
                );
                vec![pairs(theme, rows), remark(about, theme)]
            }
            _ => vec![remark(
                "No other track runs close beside it on the same layer where the line is cut.",
                theme,
            )],
        };
        Some(self.section("Crosstalk", "", body, window, cx))
    }

    /// What was taken for granted, and how far the figures can be trusted.
    fn signal_method(&mut self, found: &Followed, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let along = &found.along.first()?.1;
        let answer = self.simulation.lines.look.as_ref().and_then(|l| l.answer.as_ref());
        let mut body = vec![];
        if let Some(trust) = answer.map(|a| &a.trust) {
            let from = |v: f64| if v.is_finite() { hertz(v) } else { "any".to_owned() };
            body.push(pairs(
                &self.theme,
                vec![
                    row(
                        "Error",
                        format!("About {} % from the grid", figure_of(trust.grid_error * 100.)),
                    ),
                    row("Holds from", from(trust.hertz.start)),
                    row("Up to", from(trust.hertz.end)),
                ],
            ));
        }
        let smooth = "Copper is taken as smooth, as its roughness is not read from the board yet. Real copper loses \
                      more above a few GHz.";
        let doubts = along.doubts.iter().map(|d| d.text.clone());
        let mut words: Vec<String> = doubts
            .chain([smooth.to_owned()])
            .chain(along.assumptions.clone())
            .collect();
        for more in answer.iter().flat_map(|a| &a.trust.assumptions) {
            if !words.contains(more) {
                words.push(more.clone());
            }
        }
        body.extend(words.into_iter().map(|w| {
            div()
                .mt(px(6.))
                .text_color(self.theme.ink2)
                .child(text(w))
                .into_any_element()
        }));
        Some(self.section("Method", "", body, window, cx))
    }
}

/// What a neighbour's step leaves on a line, as shares of it. Between both tracks for a pair.
struct Noise {
    near: f64,
    /// In seconds per metre.
    far: f64,
    /// At the near end on both tracks of a pair at once.
    alike: f64,
}

fn noise(look: &Look, loud: usize) -> Option<Noise> {
    let answer = look.answer.as_ref()?;
    let own = answer.crosstalk(0, loud)?;
    if !look.cross.as_ref()?.has_partner {
        return Some(Noise {
            near: own.near,
            far: own.far,
            alike: 0.,
        });
    }
    let other = answer.crosstalk(1, loud)?;
    Some(Noise {
        near: own.near - other.near,
        far: own.far - other.far,
        alike: (own.near + other.near) / 2.,
    })
}

/// Per cent of the length that is within the tolerance, never rounded up to all of it.
fn within(judged: &Judged) -> f64 {
    ((1. - judged.outside) * 100.).floor()
}

/// A figure as it is typed, without needless noughts.
pub(super) fn plain(v: f64) -> String {
    ((v * 1000.).round() / 1000.).to_string()
}

fn seconds(v: f64) -> String {
    if v < 1e-9 {
        format!("{} ps", figure_of(v * 1e12))
    } else {
        format!("{} ns", figure_of(v * 1e9))
    }
}

fn hertz(v: f64) -> String {
    let (by, unit) = match v {
        v if v >= 1e9 => (1e9, "GHz"),
        v if v >= 1e6 => (1e6, "MHz"),
        _ => (1e3, "kHz"),
    };
    format!("{} {unit}", figure_of(v / by))
}
