//! Decoupling: the impedance a load sees into its supply, against its target, what each capacitor does, and how that
//! was worked out.

use ecad_model::NetId;
use ecad_needs::Given;
use ecad_sim::{USUAL_REGULATOR, USUAL_RIPPLE, USUAL_UP_TO};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*, px};

use crate::{
    design::names::net_short,
    panels::section::list_line,
    simulate::{
        Figure,
        fields::figure_of,
        network::{Found, hertz_text, ohms_text},
        panel::{network_chart::Chart, remark},
    },
    widgets::{
        icons, link,
        rows::{cells, grey, pairs, row},
    },
    workspace::Workspace,
};

impl Workspace {
    /// The load on show in one figure, or why there is none.
    pub(super) fn network_heading(&self, cx: &mut Context<Self>) -> AnyElement {
        let networks = &self.simulation.network;
        let Some(net) = self.simulation.net else {
            return self.heading("No supply", "No supply nets found on this board.", vec![]);
        };
        let Some(all) = &networks.found else {
            return self.heading("Solving…", "Finding the capacitors.", vec![]);
        };
        let Some(found) = networks.chosen() else {
            debug_assert!(all.is_empty());
            let about = format!(
                "No chip on {} has pins on it and on ground.",
                net_short(&self.full_net_name(net))
            );
            return self.heading("No loads", about, vec![]);
        };
        let load = self.part_reference(found.part());
        let go = self.head_button("go", "Go to it", icons::action("go", false));
        let part = found.part();
        let go = go.on_click(cx.listener(move |this, _, _, cx| this.show_part(part, cx)));
        let Some(result) = found.result() else {
            return match found.answer {
                Some(_) => self.heading("Not solved", "Fix this and it will run again.", vec![go]),
                None => self.heading(
                    "Solving…",
                    format!("{}.", networks.step.unwrap_or("Starting")),
                    vec![go],
                ),
            };
        };
        let up_to = hertz_text(self.ripple_of(net).up_to());
        match (self.supply_target(net), self.worst_of(net, result)) {
            (Some(target), Some(worst)) => {
                let title = format!("{} at {}", ohms_text(worst.ohms), hertz_text(worst.hertz));
                let about = match worst.band {
                    Some([from, to]) => format!(
                        "{load} sees more than the {} target from {} to {}. Add capacitors for that band, or bring \
                         them closer.",
                        ohms_text(target),
                        hertz_text(from),
                        hertz_text(to)
                    ),
                    None => format!("{load} stays under the {} target up to {up_to}.", ohms_text(target)),
                };
                self.heading(title, about, vec![go])
            }
            _ => {
                let peak = self.peak_of(net, result);
                let title = peak.map_or(String::new(), |(f, z)| format!("{} at {}", ohms_text(z), hertz_text(f)));
                let missing = if self.supply_volts(net).is_none() {
                    "voltage"
                } else {
                    "current step"
                };
                let about = format!(
                    "Highest impedance {load} sees up to {up_to}. Give the {missing} under Target to judge it."
                );
                self.heading(title, about, vec![go])
            }
        }
    }

    pub(super) fn network_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![self.network_supplies(window, cx)];
        let Some(net) = self.simulation.net else {
            return out;
        };
        let count = self.simulation.network.found.as_ref().map_or(0, Vec::len);
        if count > 1 {
            let rows = (0..count).filter_map(|i| self.network_line(i, cx)).collect();
            out.push(self.section("Loads", "", vec![Self::wide_rows(rows)], window, cx));
        }
        out.extend(self.network_curve(net, window, cx));
        out.push(self.network_target(net, window, cx));
        out.extend(self.network_capacitors(window, cx));
        out.extend(self.network_method(window, cx));
        out
    }

    fn network_supplies(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let nets: Vec<NetId> = self.simulation.rails.iter().map(|r| r.net).collect();
        let lines = nets.into_iter().map(|net| {
            let on = self.simulation.net == Some(net);
            let small = self
                .supply_target(net)
                .map_or(String::new(), |t| format!("Target {}", ohms_text(t)));
            let name = net_short(&self.full_net_name(net));
            list_line(
                ("network rail", net.0 as usize),
                name,
                small,
                on,
                self.row_height(),
                &self.theme,
            )
            .when(on, |s| s.bg(self.theme.pick))
            .on_click(cx.listener(move |this, _, _, cx| this.show_net_results(net, cx)))
        });
        let body = vec![Self::wide_rows(lines.collect())];
        self.section("Supplies", "", body, window, cx)
    }

    /// One load with how it stands against the target, which shows it.
    fn network_line(&self, which: usize, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let networks = &self.simulation.network;
        let found = networks.found.as_ref()?.get(which)?;
        let net = self.simulation.net?;
        let small = match (&found.answer, found.result()) {
            (_, Some(result)) => match self.worst_of(net, result) {
                Some(worst) if worst.over > 1. => format!("{}× target", figure_of(worst.over)),
                Some(_) => "Under target".to_owned(),
                None => self.peak_of(net, result).map_or(String::new(), |(_, z)| ohms_text(z)),
            },
            (Some(_), None) => "Not solved".to_owned(),
            (None, None) => "…".to_owned(),
        };
        let on = networks.chosen == which;
        let name = self.part_reference(found.part());
        let line = list_line(("network load", which), name, small, on, self.row_height(), &self.theme);
        Some(
            line.when(on, |s| s.bg(self.theme.pick))
                .on_click(cx.listener(move |this, _, _, cx| this.show_network_load(which, cx))),
        )
    }

    fn network_curve(&mut self, net: NetId, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let found = self.simulation.network.chosen()?;
        let result = found.result()?.clone();
        let mut names: Vec<String> = found
            .decoupling
            .network
            .capacitors
            .iter()
            .map(|c| self.part_reference(c.passed.part))
            .collect();
        names.push("Regulator".to_owned());
        names.push("Planes".to_owned());
        let chart = Chart {
            curve: result.curve.clone(),
            target: self.supply_target(net),
            up_to: self.ripple_of(net).up_to(),
            trusted_below: result.trusted_below,
            names,
            hover: self.simulation.network.hover,
        };
        let theme = self.theme.clone();
        let body = vec![
            self.network_chart(chart, cx),
            remark(
                "Shaded red where the target is exceeded, grey where it isn't judged. The pointer shows the impedance \
                 and what carries most there, and the board rings the capacitors at that frequency. Near a peak, \
                 current goes round between parts, so a share can pass 100 %.",
                &theme,
            ),
        ];
        Some(self.section("Impedance", "", body, window, cx))
    }

    fn network_target(&mut self, net: NetId, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let full = self.full_net_name(net);
        let shown = |v: Option<f64>, by: f64| move |_: &Self| v.map_or(String::new(), |v| figure_of(v * by));
        let ripple = self.ripple_of(net);
        let step = self.step_of(net);
        let fields = [
            (
                Figure::SupplyVolts(net),
                "Supply, V",
                format!("Voltage of {full}"),
                ripple.volts,
                1.,
            ),
            (
                Figure::Ripple(net),
                "Ripple, %",
                format!("Ripple on {full}"),
                ripple.share,
                100.,
            ),
            (
                Figure::Step(net),
                "Step, A",
                format!("Current step on {full}"),
                ripple.step,
                1.,
            ),
            (
                Figure::UpTo(net),
                "Up to, MHz",
                format!("Target up to on {full}"),
                ripple.up_to,
                1e-6,
            ),
            (
                Figure::RegulatorOhms(net),
                "Regulator, mΩ",
                format!("Regulator resistance on {full}"),
                ripple.ohms,
                1e3,
            ),
            (
                Figure::RegulatorHenries(net),
                "Regulator, nH",
                format!("Regulator inductance on {full}"),
                ripple.henries,
                1e9,
            ),
        ];
        let mut facts = vec![];
        for (what, label, name, value, by) in fields {
            let typed = self.figure_field(what, name, shown(value, by), window, cx);
            facts.push((label.into(), typed.w(px(76.)).into_any_element()));
        }
        let target = match (self.supply_volts(net), step) {
            (None, _) => "Give the voltage".to_owned(),
            (_, None) => "Give the step".to_owned(),
            _ => self.supply_target(net).map_or_else(String::new, ohms_text),
        };
        facts.push(row("Target", target));
        let mut sources = vec![];
        if let (None, Some(volts)) = (ripple.volts, self.known_volts(net)) {
            let from = if self.supply_of(net).is_some() {
                "power setup"
            } else {
                "net name"
            };
            sources.push(row("Supply", format!("{} V, from the {from}", figure_of(volts))));
        }
        if ripple.share.is_none() {
            sources.push(row("Ripple", format!("{:.0} %, our default", USUAL_RIPPLE * 100.)));
        }
        if let Some((amps, true)) = step {
            sources.push(row("Step", format!("{} A, none to all loads draw", figure_of(amps))));
        }
        if ripple.up_to.is_none() {
            sources.push(row("Up to", format!("{}, our default", hertz_text(USUAL_UP_TO))));
        }
        if ripple.ohms.is_none() || ripple.henries.is_none() {
            let [ohms, henries] = USUAL_REGULATOR;
            sources.push(row(
                "Regulator",
                format!("{} mΩ, {} nH, Intel PDN Tool", ohms * 1e3, henries * 1e9),
            ));
        }
        sources.push(row("Method", "V · ripple / step, Smith 1999"));
        let theme = self.theme.clone();
        let mut body = vec![pairs(&theme, facts)];
        body.push(div().mt(px(6.)).child(pairs(&theme, sources)).into_any_element());
        self.section("Target", "", body, window, cx)
    }

    fn network_capacitors(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let found = self.simulation.network.chosen()?;
        let hertz = self.network_hertz();
        let theme = &self.theme;
        let titles = [(0., "Part"), (64., "Copper"), (52., "Share")];
        let titles = titles.map(|(wide, name)| (wide, grey(name, theme)));
        let mut body = vec![cells(titles.into()).into_any_element()];
        let result = found.result();
        let at = hertz.and_then(|f| result.map(|r| r.curve.hertz.iter().position(|h| *h >= f).unwrap_or(0)));
        let mut order: Vec<usize> = (0..found.decoupling.network.capacitors.len()).collect();
        if let (Some(result), Some(at)) = (result, at) {
            order.sort_by(|a, b| result.curve.shares[*b][at].total_cmp(&result.curve.shares[*a][at]));
        }
        for i in order {
            body.push(self.network_capacitor(found, i, at, cx));
        }
        let when = hertz.map_or(String::new(), |f| format!(" at {}", hertz_text(f)));
        body.push(remark(
            format!("Inductance of the copper from the load, and the share of its current{when}."),
            theme,
        ));
        let assumed = found
            .decoupling
            .figures
            .iter()
            .filter(|f| f.esr == Given::Assumed)
            .count();
        if assumed > 0 {
            body.push(remark(
                format!(
                    "{assumed} without an ESR field are taken as 10 mΩ (Novak, 2012). Most small ones have more, so \
                     peaks show higher and dips lower than they are."
                ),
                theme,
            ));
        }
        for (part, why) in &found.decoupling.left_out {
            body.push(remark(format!("{} left out. {why}", self.part_reference(*part)), theme));
        }
        let count = found.decoupling.network.capacitors.len().to_string();
        Some(self.section("Capacitors", count, body, window, cx))
    }

    fn network_capacitor(&self, found: &Found, which: usize, at: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        let capacitor = &found.decoupling.network.capacitors[which];
        let part = capacitor.passed.part;
        let footprint = &self.design.board.footprints[part];
        let name = link(("network part", part), footprint.reference().to_owned(), &self.theme)
            .flex_none()
            .on_click(cx.listener(move |this, _, _, cx| this.show_part(part, cx)));
        let case = found.decoupling.figures[which].case.clone().unwrap_or_default();
        let about = format!("{} {case}", footprint.value());
        let value = div().min_w_0().truncate().text_color(self.theme.ink3).child(about);
        let name = div().flex().gap(px(7.)).child(name).child(value);
        let result = found.result();
        let copper = result.and_then(|r| r.copper.get(which).copied());
        let copper = match copper {
            Some(Some(h)) => format!("{:.2}\u{a0}nH", h * 1e9),
            Some(None) => "Not joined".to_owned(),
            None => "–".to_owned(),
        };
        let share = result
            .zip(at)
            .and_then(|(r, at)| r.curve.shares.get(which)?.get(at).copied());
        let share = share.map_or("–".to_owned(), |s| format!("{:.0} %", s * 100.));
        let columns = vec![
            (0., name.into_any_element()),
            (64., copper.into_any_element()),
            (52., share.into_any_element()),
        ];
        cells(columns).h(px(26.)).into_any_element()
    }

    fn network_method(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let found = self.simulation.network.chosen()?;
        let answer = found.answer.as_ref()?.as_ref().ok()?;
        let result = answer.result.clone();
        let seconds = answer.seconds;
        let mut facts = vec![
            row("Method", "Lumped network, Smith 1999"),
            row("Copper", "Partial inductances, Ruehli 1972"),
            row("ESL", "Cain, AVX, by case"),
            row(
                "All at once",
                format!("{:.2} nH, shared {:.2} nH", result.together * 1e9, result.shared * 1e9),
            ),
            row("Error", format!("About {:.0}%, copper only", result.error * 100.)),
            row("Time", format!("{seconds:.1} s")),
        ];
        let mut words = vec![
            "Each capacitor is its value, ESR and ESL in a row, with the copper from the load to it. What all paths \
             share, mostly the load's own pins and vias, is in front of them."
                .to_owned(),
            "DC bias, which takes much of the value of a small X5R or X7R part, is left out: no published curve fits \
             every part. Inside the chip, its package and die decide above about 100 MHz."
                .to_owned(),
        ];
        match &result.planes {
            Some(planes) => {
                let layers = planes.layers.map(|l| self.design.layer_name(l));
                facts.push(row(
                    "Planes",
                    format!("{} and {}, {:.0} pF", layers[0], layers[1], planes.farads() * 1e12),
                ));
                if planes.cavity.is_some() {
                    words.push(
                        "The planes are a rectangle and resonate as a cavity (Xu, Wang and Hubing, 2003). \
                         Capacitors don't damp their resonances here, so real peaks are lower."
                            .to_owned(),
                    );
                } else {
                    words.push(format!(
                        "The planes aren't a rectangle, so only their capacitance is worked out. Nothing is judged \
                         above {}, where planes of their size would first resonate.",
                        hertz_text(planes.box_resonance)
                    ));
                }
                if planes.assumed {
                    words.push("The stackup gives no dielectric constant or loss for them, so FR-4 is taken.".into());
                }
            }
            None => facts.push(row("Planes", "None")),
        }
        let theme = self.theme.clone();
        let body = std::iter::once(pairs(&theme, facts)).chain(
            words
                .into_iter()
                .map(|w| div().mt(px(6.)).text_color(theme.ink2).child(w).into_any_element()),
        );
        Some(self.section("Method", "", body.collect(), window, cx))
    }
}
