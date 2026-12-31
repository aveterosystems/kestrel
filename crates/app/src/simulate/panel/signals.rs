//! A line held against its target, its length, delay and loss, and what its neighbour leaves on it.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    design::names::net_short,
    simulate::{
        Figure,
        fields::figure_of,
        panel::{as_made::tolerances_in_words, remark},
        signals::{Followed, Look, Scope, Signal, USUAL_TOLERANCE, is_off, signal_name},
    },
    widgets::rows::{pairs, row, text},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn signal_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.simulation.lines.scope == Scope::Board {
            return self.board_signal_sections(window, cx);
        }
        let lines = &self.simulation.lines;
        let (chosen, found) = (lines.chosen, lines.found.clone());
        let mut out = vec![];
        if let Some(signal) = chosen.filter(|_| lines.problems.is_empty()) {
            out.extend(self.speed_section(signal, window, cx));
            out.push(self.edge_section(signal, window, cx));
            out.push(self.target_section(signal, window, cx));
            if let Some(found) = &found {
                out.extend(self.worst_places(window, cx));
                out.extend(self.cross_section(window, cx));
                out.extend(self.as_made_section(window, cx));
                out.push(self.travel_section(found, window, cx));
                out.extend(self.crosstalk_section(signal, window, cx));
            }
            out.push(self.width_section(signal, window, cx));
        }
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
        if let Some([low, high]) = judged.met {
            rows.push(row("Seen by the edge", format!("{low:.1} to {high:.1} Ω")));
        }
        let known = self.simulation.lines.found.is_some();
        if let Some(target) = self.target_of(signal).filter(|_| known) {
            let why = match judged.usual {
                _ if judged.missing > 0. => "no return path",
                None => "not calculated",
                Some(usual) if is_off(usual, target) => "off target",
                Some(_) if !judged.passes(target) => "out of range in places",
                Some(_) => "",
            };
            let verdict = div()
                .flex()
                .gap(px(7.))
                .child(self.verdict(judged.passes(target)))
                .child(div().text_color(self.theme.ink3).child(why));
            rows.push(("Result".into(), verdict.into_any_element()));
        }
        let about = match self.target_of(signal) {
            None => "Typical targets: 50 Ω single-ended, 90 Ω USB, 85 or 100 Ω PCI Express, 100 Ω Ethernet and HDMI."
                .to_owned(),
            Some(_) => "Short mismatches at pins and vias are averaged over the edge.".to_owned(),
        };
        let mut body = vec![pairs(&self.theme, rows)];
        body.extend(self.unfilled_areas());
        body.push(remark(about, &self.theme));
        self.section("Impedance", "", body, window, cx)
    }

    /// Areas without their filling make a way back look missing, so this stands beside the verdict.
    fn unfilled_areas(&self) -> Option<AnyElement> {
        let doubts = &self.simulation.lines.found.as_ref()?.along.first()?.1.doubts;
        let words = match &doubts[..] {
            [] => return None,
            [one] => one.text.clone(),
            many => format!(
                "{} copper areas haven't been filled, so return paths may look missing. Fill all areas, then \
                    reopen the board.",
                many.len()
            ),
        };
        let warning = div().mt(px(6.)).text_color(self.theme.err);
        Some(warning.child(text(words)).into_any_element())
    }

    fn travel_section(&mut self, found: &Followed, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let hertz = self.simulation.setup.signals.hertz;
        let value = |this: &Self| plain(this.simulation.setup.signals.hertz / 1e9);
        let typed = self.figure_field(Figure::Hertz, "Frequency for the loss in gigahertz", value, window, cx);
        let unit = self.unit();
        let own = found.travel(found.signal.net, hertz);
        let time = |delay: Option<f64>| delay.map_or("not known".to_owned(), seconds);
        let way = |length: f64, delay: Option<f64>| format!("{}, {}", unit.full(length, 2), time(delay));
        let mut unknown = own.unknown;
        let mut rows = match found.signal.partner {
            None => vec![
                row("Length", unit.full(own.length, 2)),
                row("Delay", own.known_delay().map_or("Not known".to_owned(), seconds)),
            ],
            Some(partner) => {
                let other = found.travel(partner, hertz);
                unknown += other.unknown;
                let (longer, later) = own.apart(&other);
                vec![
                    row("Positive", way(own.length, own.known_delay())),
                    row("Negative", way(other.length, other.known_delay())),
                    row("Difference", way(longer, later)),
                ]
            }
        };
        rows.push(("Freq., GHz".into(), typed.w(px(76.)).into_any_element()));
        let loss = own.known_loss().map_or("Not known".to_owned(), |[all, each]| {
            format!("{} dB, {} dB per 100 mm", figure_of(all), figure_of(each))
        });
        rows.push(row("Loss", loss));
        let mut body = vec![pairs(&self.theme, rows)];
        if unknown > 0. {
            let length = unit.full(unknown, 2);
            body.push(remark(
                format!("{length} has no impedance and isn't included."),
                &self.theme,
            ));
        }
        body.push(remark("Includes branches, but not vias or pads.", &self.theme));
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
                    row("Far end", format!("{} per 10 mm", share(noise.far * 0.01 / rise))),
                ];
                if signal.partner.is_some() && cross.has_partner {
                    rows.push(row("Common mode", share(noise.alike)));
                }
                let edge = seconds(rise);
                let of = if signal.partner.is_some() && cross.has_partner {
                    "between the two tracks"
                } else {
                    "on this line"
                };
                let about = format!(
                    "Percentage of a step on the neighbour, {of}, at the section. Far end assumes a {edge} rise \
                        time."
                );
                vec![pairs(theme, rows), remark(about, theme)]
            }
            _ => vec![remark("No parallel track on this layer at the section.", theme)],
        };
        let mut body = body;
        body.extend(self.aggressor_rows(signal, cx));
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
                        format!("About {} %, mesh only", figure_of(trust.grid_error * 100.)),
                    ),
                    row("Valid from", from(trust.hertz.start)),
                    row("Up to", from(trust.hertz.end)),
                ],
            ));
        }
        let smooth = "Assumes smooth copper. Real copper loses more above a few GHz.";
        let mut words = vec![smooth.to_owned()];
        if let Some(Ok(_)) = self.simulation.lines.running.course {
            let left_out =
                "Edge along the track: vias count as delay only. No loss, no crosstalk. A series part ends the net.";
            words.push(left_out.into());
        }
        if let Some(made) = self.simulation.lines.look.as_ref().and_then(|l| l.made.as_ref()) {
            words.extend(tolerances_in_words(&made.tolerances));
        }
        words.extend(along.assumptions.iter().cloned());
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

/// A figure as it is typed, without needless noughts.
pub(super) fn plain(v: f64) -> String {
    ((v * 1000.).round() / 1000.).to_string()
}

pub(super) fn seconds(v: f64) -> String {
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
