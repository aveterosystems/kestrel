//! IBIS models on the pins of a line, what the edge does at each receiver against its thresholds, and which resistor
//! in series at the driver meets them soonest.

use ecad_sim::{ibis::Corner, signals::Verdict};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    simulate::{panel::remark, signals::Course},
    widgets::{
        Seg, choice, chooser, link, opens,
        rows::{cells, grey, pairs},
        seg, small_button, tip,
    },
    workspace::Workspace,
};

/// How wide the columns of the receivers and of the resistors are.
const FIGURES: [f32; 4] = [-58., -64., -46., -44.];
const RESISTORS: [f32; 3] = [-56., -56., -60.];

impl Workspace {
    /// A chooser of the model on every pin, and the corner and the edge they are used with.
    pub(super) fn ibis_rows(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(route) = self.route().cloned() else {
            return div().into_any_element();
        };
        let attached = self.attached();
        let mut out = vec![cells(vec![
            (0., grey("Pin", &self.theme)),
            (-150., grey("IBIS model", &self.theme)),
        ])];
        for pin in 0..route.pins.len() {
            let now = attached.iter().find(|(number, ..)| *number == pin);
            let label = now.map_or("None".into(), |(_, a, _)| a.model.clone());
            let button = chooser(("pin model", pin), "IBIS model", label, &self.theme)
                .h(px(21.))
                .w(px(150.));
            let button = opens(button, cx, move |this, at, window, cx| {
                let list = this.model_menu(pin);
                this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
            });
            let name = self.pin_name(pin);
            let tip = tip(&self.theme, name.clone(), String::new());
            let name = div()
                .id(("model pin", pin))
                .truncate()
                .tooltip(tip)
                .child(name)
                .into_any_element();
            out.push(cells(vec![(0., name), (-150., button.into_any_element())]).h(px(27.)));
        }
        let mut body = div().mt(px(10.)).children(out);
        for (pin, attached, from_kicad) in &attached {
            let said = match self.model_file(&attached.file) {
                Some(Err(why)) => Some(format!(
                    "{}: couldn't read {}: {why}",
                    self.pin_name(*pin),
                    attached.file
                )),
                Some(Ok(ibis))
                    if ibis.component(&attached.component).is_none() || ibis.model(&attached.model).is_none() =>
                {
                    Some(format!(
                        "{}: no {} in {}.",
                        self.pin_name(*pin),
                        attached.model,
                        attached.file
                    ))
                }
                _ => from_kicad.then(|| format!("{}: from Sim fields in the schematic.", self.pin_name(*pin))),
            };
            body = body.children(said.map(|said| remark(said, &self.theme)));
        }
        if !attached.is_empty() {
            body = body.child(self.corner_and_edge(cx));
        }
        body.into_any_element()
    }

    /// None, the models of the files on this line, and another file.
    fn model_menu(&self, pin: usize) -> Vec<Option<MenuLine>> {
        let attached = self.attached();
        let now = attached
            .iter()
            .find(|(number, ..)| *number == pin)
            .map(|(_, a, _)| a.clone());
        let mut list = vec![Some(
            MenuLine::new("None", move |this, _, cx| this.set_pin_model(pin, None, cx)).on(now.is_none()),
        )];
        let mut files: Vec<String> = attached.iter().map(|(_, a, _)| a.file.clone()).collect();
        files.sort();
        files.dedup();
        for file in files {
            let Some(Ok(ibis)) = self.model_file(&file) else {
                continue;
            };
            list.push(None);
            for model in &ibis.models {
                let is_on = now
                    .as_ref()
                    .is_some_and(|a| a.file == file && a.model.eq_ignore_ascii_case(&model.name));
                let (file, name) = (file.clone(), model.name.clone());
                let line = MenuLine::new(model.name.clone(), move |this, _, cx| {
                    this.set_pin_model(pin, Some((file.clone(), name.clone())), cx)
                });
                list.push(Some(line.on(is_on)));
            }
        }
        list.push(None);
        list.push(Some(MenuLine::new("Choose a file…", move |this, window, cx| {
            this.choose_model_file(pin, window, cx)
        })));
        list
    }

    fn corner_and_edge(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let corner = Corner::ALL.iter().position(|c| *c == self.corner());
        let names = ["Typ", "Min", "Max"].map(choice).into();
        let corners = seg(
            "model corner",
            Seg::Wide,
            names,
            corner,
            &self.theme,
            cx,
            |this, i, _, cx| this.set_corner(Corner::ALL[i], cx),
        );
        let mut rows = vec![("Corner".into(), corners.into_any_element())];
        if self.driver_has_model() {
            let falling = self.drive().is_some_and(|drive| drive.falling);
            let names = ["Rising", "Falling"].map(choice).into();
            let on = Some(usize::from(falling));
            let edges = seg("model edge", Seg::Wide, names, on, &self.theme, cx, |this, i, _, cx| {
                this.set_falling(i == 1, cx)
            });
            rows.push(("Edge".into(), edges.into_any_element()));
        }
        div().mt(px(8.)).child(pairs(&self.theme, rows)).into_any_element()
    }

    /// What the edge did at each receiver with a model, against its own Vinl and Vinh.
    pub(super) fn threshold_table(&self, course: &Course, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let shown = self.simulation.lines.running.receiver().map(|r| r.0);
        let table = |name: AnyElement, figures: [AnyElement; 4]| {
            cells(
                [(0., name)]
                    .into_iter()
                    .chain(FIGURES.into_iter().zip(figures))
                    .collect(),
            )
        };
        let head = ["Over, V", "Under, V", "At, ns", "Vin"].map(|t| grey(t, theme));
        let mut lines = vec![table(grey("Pin", theme), head)];
        for (pin, verdict) in &course.verdicts {
            let figure = |text: String| div().child(text).into_any_element();
            let meets = div()
                .text_color(if verdict.meets { theme.ink } else { theme.warn })
                .child(if verdict.meets { "Meets" } else { "Fails" })
                .into_any_element();
            let at = verdict
                .crossings
                .map_or("–".into(), |[_, far]| format!("{:.2}", far * 1e9));
            let figures = [
                figure(format!("{:.2}", verdict.overshoot)),
                figure(format!("{:.2}", verdict.undershoot)),
                figure(at),
                meets,
            ];
            let pin = *pin;
            let name = link(("judged", pin), self.pin_name(pin), theme)
                .tooltip(tip(theme, self.pin_name(pin), String::new()))
                .text_color(if Some(pin) == shown {
                    self.trace_colours()[1]
                } else {
                    theme.ink
                })
                .on_click(cx.listener(move |this, _, _, cx| this.choose_receiver(pin, cx)));
            lines.push(table(name.into_any_element(), figures));
        }
        let failing = course.verdicts.iter().filter(|(_, verdict)| !verdict.meets);
        let said =
            failing.map(|(pin, verdict)| remark(format!("{}: {}.", self.pin_name(*pin), failure(verdict)), theme));
        div().mt(px(6.)).children(lines).children(said).into_any_element()
    }

    /// A button that tries every resistor at the driver, and what each did.
    pub(super) fn resistor_rows(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let trying = self.simulation.lines.running.tried.is_trying();
        let tried = self.tried();
        let button = small_button(
            "try resistors",
            if trying { "Trying…" } else { "Try E24 resistors" },
            &theme,
        )
        .on_click(cx.listener(|this, _, _, cx| this.try_resistors(cx)));
        let mut out = div().mt(px(10.)).child(div().flex().child(button));
        let Some((tried, best)) = tried else {
            return out.into_any_element();
        };
        let table = |name: AnyElement, figures: [AnyElement; 3]| {
            cells(
                [(0., name)]
                    .into_iter()
                    .chain(RESISTORS.into_iter().zip(figures))
                    .collect(),
            )
        };
        let head = ["Rising", "Falling", "Delay, ns"].map(|t| grey(t, &theme));
        out = out.child(table(grey("Series R", &theme), head));
        let series = self.drive().and_then(|d| d.series).unwrap_or(0.);
        for (at, one) in tried.iter().enumerate() {
            let name = format!("{} Ω", one.ohms);
            let ohms = one.ohms;
            let name = link(("resistor", at), name, &theme)
                .text_color(if ohms == series { theme.link } else { theme.ink })
                .on_click(cx.listener(move |this, _, _, cx| this.use_resistor(ohms, cx)));
            let edge = |at: usize| {
                let meets = one.edges[at].iter().all(|(_, verdict)| verdict.meets);
                let colour = if meets { theme.ink } else { theme.warn };
                div()
                    .text_color(colour)
                    .child(if meets { "Meets" } else { "Fails" })
                    .into_any_element()
            };
            let delay = div().child(if one.delay().is_finite() {
                format!("{:.2}", one.delay() * 1e9)
            } else {
                "–".into()
            });
            out = out.child(table(
                name.into_any_element(),
                [edge(0), edge(1), delay.into_any_element()],
            ));
        }
        let about = match best {
            Some(at) => format!(
                "Best: {} Ω, the least delay that meets every receiver's Vinl and Vinh. Click one to use it.",
                tried[at].ohms
            ),
            None => "None meets every receiver's Vinl and Vinh.".into(),
        };
        out.child(remark(about, &theme)).into_any_element()
    }
}

/// Why an edge failed its receiver's thresholds.
fn failure(verdict: &Verdict) -> &'static str {
    match verdict.crossings {
        None => "doesn't reach the far threshold",
        Some(_) => "rings back between Vinl and Vinh",
    }
}
