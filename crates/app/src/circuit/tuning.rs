//! Tuning, as KiCad's tuners do it: a part named here gets a slider from half its value to twice
//! it, or over a wiper's whole travel. Moving it runs the analysis again behind the window a moment
//! after it stops, and a run still going is ended, so that the plot follows the slider.

use std::time::Duration;

use ecad_spice::{Netlist, Project, engineering, runs::Tunable};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::ways::Entry;
use crate::{
    background::in_background,
    checks::schematic::simulation_project,
    widgets::{icon_button, icons::CLOSE, rows::text, slider},
    workspace::Workspace,
};

/// How long the slider rests before the analysis runs again.
const REST: Duration = Duration::from_millis(150);

/// One part tuned by hand.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tuner {
    pub reference: String,
    pub value: f64,
    /// Where the slider goes from and to.
    pub range: [f64; 2],
    pub unit: &'static str,
}

impl Tuner {
    pub(crate) fn new(part: &Tunable) -> Self {
        Self {
            reference: part.reference.clone(),
            value: part.value,
            range: part.range(),
            unit: part.unit,
        }
    }

    /// Where the value stands along the slider, from 0 to 1.
    fn share(&self) -> f32 {
        let [low, high] = self.range;
        ((self.value - low) / (high - low)).clamp(0.0, 1.0) as f32
    }
}

impl Workspace {
    /// A box for the part to tune, and a slider for each part tuned.
    pub(super) fn tuners(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = vec![self.way_row(Entry::Tune, "Part", window, cx)];
        let theme = self.theme.clone();
        for (at, tuner) in self.circuit.ways.tuners.clone().into_iter().enumerate() {
            let range = tuner.range;
            let moved = slider(
                ("tune", at),
                "Tune",
                tuner.share(),
                true,
                &theme,
                cx,
                move |this, share, _, cx| {
                    let value = range[0] + (range[1] - range[0]) * f64::from(share);
                    this.tune(at, value, cx);
                },
            );
            let value = match tuner.unit {
                "" => format!("{:.3}", tuner.value),
                unit => engineering(tuner.value, unit),
            };
            let remove = icon_button(("untune", at), "Stop tuning", CLOSE, true, &theme)
                .on_click(cx.listener(move |this, _, _, cx| this.untune(at, cx)));
            let row = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_h(px(28.))
                .debug_selector(move || format!("tuner {at}"))
                .child(div().w(px(44.)).flex_none().truncate().child(tuner.reference.clone()))
                .child(moved)
                .child(div().w(px(64.)).flex_none().text_right().child(text(value)))
                .child(remove);
            rows.push(row.into_any_element());
        }
        rows
    }

    /// Finds the part in the circuit behind the window and tunes it, or says why it can't be.
    pub(super) fn add_tuner(&mut self, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        let reference = typed.trim().to_owned();
        self.circuit.way_boxes.fill(&Entry::Tune, String::new(), (), window, cx);
        if reference.is_empty() {
            return;
        }
        if self
            .circuit
            .ways
            .tuners
            .iter()
            .any(|t| t.reference.eq_ignore_ascii_case(&reference))
        {
            return self.flash(format!("{reference} is tuned already."), cx);
        }
        let design = self.design.clone();
        let project = simulation_project(&design).unwrap_or_else(|| Project {
            folder: std::env::temp_dir(),
            shared_symbols: None,
        });
        let find = move || {
            let netlist = Netlist::read(&design.schematic, &design.nets, &project);
            Tunable::find(&netlist, &reference)
        };
        cx.spawn(async move |this, cx| {
            let Ok(task) = this.update(cx, |_, cx| in_background(find, cx)) else {
                return;
            };
            let found = task.await.unwrap_or_else(|| Err("The part couldn't be read.".into()));
            let _ = this.update(cx, |this, cx| match found {
                Ok(part) => {
                    this.circuit.ways.tuners.push(Tuner::new(&part));
                    this.keep_circuit_ways(cx);
                    cx.notify();
                }
                Err(why) => this.flash(why, cx),
            });
        })
        .detach();
    }

    /// Gives a tuned part its value, and runs again once the slider rests.
    pub(crate) fn tune(&mut self, at: usize, value: f64, cx: &mut Context<Self>) {
        let Some(tuner) = self.circuit.ways.tuners.get_mut(at) else {
            return;
        };
        if tuner.value == value {
            return;
        }
        tuner.value = value;
        cx.notify();
        let resting = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;
            let _ = this.update(cx, |this, cx| {
                this.keep_circuit_ways(cx);
                if this.circuit.analysis().command().is_ok() {
                    this.run_circuit(cx);
                }
            });
        });
        // A new value drops the wait for the last one, so only the value it rests at is run.
        self.circuit.tuning = Some(resting);
    }

    fn untune(&mut self, at: usize, cx: &mut Context<Self>) {
        if at < self.circuit.ways.tuners.len() {
            self.circuit.ways.tuners.remove(at);
            self.keep_circuit_ways(cx);
        }
        cx.notify();
    }
}
