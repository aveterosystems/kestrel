//! Decoupling: what each capacitor of the load on show does, and how that was worked out.

use ecad_needs::Given;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    simulate::{
        network::{Found, hertz_text},
        panel::remark,
    },
    widgets::{
        link,
        rows::{cells, grey, pairs, row},
    },
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn network_capacitors(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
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
        let words = match hertz {
            Some(f) => format!(
                "Inductance of the copper from the load, and the share of its current at {}.",
                hertz_text(f)
            ),
            None => {
                "Inductance of the copper from the load. Point at the chart for the share of its current.".to_owned()
            }
        };
        body.push(remark(words, theme));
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

    pub(super) fn network_method(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let found = self.simulation.network.chosen()?;
        let answer = found.answer.as_ref()?.as_ref().ok()?;
        let result = answer.result.clone();
        let seconds = answer.seconds;
        let mut facts = vec![
            row("Method", "Lumped network, Smith 1999"),
            row("Copper", "Partial inductances, Ruehli 1972"),
            row("ESL", "Cain, AVX, by case"),
            row("Ripple", "2 % unless typed, AMD UG863"),
            row(
                "Up to",
                "Where pins and vias alone reach the target, AMD UG863, Intel PDN Tool 2.0",
            ),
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
             every part. Above where the load's own pins and vias reach the target, no capacitor on the board can help: \
             the package and die decide."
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
                        "The planes are within 0.5 % of a rectangle and resonate as a cavity (Xu, Wang and Hubing, 2003). \
                         Capacitors don't damp their resonances here, so real peaks are lower."
                            .to_owned(),
                    );
                } else {
                    words.push(format!(
                        "The planes aren't close enough to a rectangle, so only their capacitance is worked out. Nothing is judged \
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
