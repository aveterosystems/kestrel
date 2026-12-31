//! Which signals are plotted: the list in the panel, switching one from there or with the probe, and what of the
//! sheets has the colour of its trace. They are kept in KiCad's workbook.

use std::sync::Arc;

use ecad_nets::{Item, Page, pins, stacked};
use ecad_render::Plotted;
use ecad_spice::netlist::spice_name;
use gpui::{
    AnyElement, Context, Hsla, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, Window, div,
    prelude::*, px,
};

use super::{Ran, State, probe::PROBE};
use crate::{
    layout::Panel,
    widgets::{button, tick, tip},
    workspace::Workspace,
};

impl Workspace {
    /// What the analysis chosen found last, if it ran.
    pub(crate) fn ran_as_chosen(&self) -> Option<Arc<Ran>> {
        let ran = self.circuit.ran.as_ref();
        ran.filter(|ran| ran.analysis.index() == self.circuit.chosen).cloned()
    }

    /// Whether the schematic is still the one that was simulated.
    pub(super) fn is_up_to_date(&self, ran: &Ran) -> bool {
        ran.state == self.schematic_state()
    }

    pub(super) fn schematic_state(&self) -> State {
        (self.edition, self.drafting.history().version())
    }

    /// Plots a signal of an analysis, or takes it out of the plot again, and keeps that in the workbook. True when it is
    /// plotted now.
    pub(super) fn switch_signal(&mut self, analysis: usize, signal: &str, cx: &mut Context<Self>) -> bool {
        let plotted = &mut self.circuit.plotted[analysis];
        let place = plotted.iter().position(|s| s.eq_ignore_ascii_case(signal));
        match place {
            Some(place) => _ = plotted.remove(place),
            None => plotted.push(signal.to_owned()),
        }
        if let Err(why) = self.save_circuit_setup(analysis) {
            self.flash(why, cx);
        }
        self.follow_sheet_style(cx);
        cx.notify();
        place.is_none()
    }

    /// The probe, and a switch for each signal found and for each that waits for the next run.
    pub(super) fn signals_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let ran = self.ran_as_chosen();
        let theme = self.theme.clone();
        let analysis = self.circuit.chosen;
        let mut body = vec![];
        if self.plots_no_signals().is_none() {
            let on = self.probes();
            let probe = button("probe", "Probe", &theme)
                .when(on, |s| s.bg(theme.pick).text_color(theme.pick_ink))
                .aria_toggled(on.into())
                .tooltip(tip(
                    &theme,
                    "Click wires and pins on the schematic to plot them",
                    self.keys.text(PROBE),
                ))
                .on_click(cx.listener(|this, _, window, cx| this.switch_probe(window, cx)));
            body.push(div().flex().pb(px(6.)).child(probe).into_any_element());
        }
        let plotted = self.circuit.plotted[analysis].clone();
        let found = ran.as_ref().map_or(&[][..], |ran| &ran.listed);
        let waiting: Vec<&String> = plotted.iter().filter(|s| !found.contains(s)).collect();
        let line = |id, signal: &String, cx: &mut Context<Self>| {
            let name = signal.clone();
            tick(id, signal.clone(), plotted.contains(signal), &theme)
                .on_click(cx.listener(move |this, _, _, cx| _ = this.switch_signal(analysis, &name, cx)))
                .into_any_element()
        };
        body.extend(
            found
                .iter()
                .enumerate()
                .map(|(n, signal)| line(("signal", n), signal, cx)),
        );
        if !waiting.is_empty() {
            let words = div().pt(px(4.)).text_color(theme.ink3).child("On the next run");
            body.push(words.into_any_element());
            let lines = waiting.iter().enumerate();
            body.extend(lines.map(|(n, signal)| line(("waiting signal", n), signal, cx)));
        }
        self.section("Signals", "", body, window, cx)
    }

    /// The nets and pins that are plotted, in the colours of their traces, while the results are on show.
    pub(crate) fn plotted_on_sheets(&self) -> Arc<Plotted> {
        let is_on_show = self.circuit_shown() && self.settings.layout.is_seen(Panel::Simulation);
        let ran = self.ran_as_chosen().filter(|ran| is_on_show && !ran.is_one_point());
        let Some(ran) = ran else { return Arc::default() };
        let mut plotted = Plotted::default();
        for (_, signal, colour) in self.chosen_signals(&ran) {
            let colour = rgb(colour);
            match signal.strip_prefix("V(").and_then(|s| s.strip_suffix(')')) {
                Some(node) => plotted.nets.extend(self.nets_at(node).map(|net| (net, colour))),
                None => {
                    let pin = ran.netlist.pin_of(&signal);
                    let pins = pin.map_or(vec![], |(reference, number)| self.pins_called(reference, number));
                    plotted.pins.extend(pins.into_iter().map(|pin| (pin, colour)));
                }
            }
        }
        Arc::new(plotted)
    }

    /// The nets that SPICE knows by this name.
    fn nets_at<'a>(&'a self, node: &'a str) -> impl Iterator<Item = Arc<str>> + 'a {
        let nets = &self.design.nets;
        let names = nets.all().map(|net| nets.name(net));
        names
            .filter(|name| !name.is_empty() && spice_name(name, &mut 0).eq_ignore_ascii_case(node))
            .map(Arc::from)
    }

    /// Where a pin of a part is on the sheets.
    pub(super) fn pins_called(&self, reference: &str, number: &str) -> Vec<(u32, Item)> {
        let schematic = &self.design.schematic;
        let mut found = vec![];
        for page in (0..schematic.instances.len()).filter_map(|at| Page::new(schematic, at)) {
            for (at, symbol) in (0..).zip(page.sheet().symbols.iter()) {
                if page.reference(symbol) != reference {
                    continue;
                }
                let is_it = |n: &str| n == number || stacked(n).is_some_and(|all| all.iter().any(|n| n == number));
                let all = (0..).zip(pins(page.sheet(), symbol, page.unit(symbol)));
                let its = all.filter(|(_, pin)| is_it(&pin.number));
                found.extend(its.map(|(place, _)| (page.instance as u32, Item::Pin(at, place))));
            }
        }
        found
    }
}

fn rgb(colour: Hsla) -> [u8; 3] {
    let Rgba { r, g, b, .. } = colour.into();
    [r, g, b].map(|c| (c * 255.).round() as u8)
}
