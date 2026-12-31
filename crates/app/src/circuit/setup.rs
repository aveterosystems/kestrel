//! The analyses and their settings: read from KiCad's simulator workbook, or from the analysis
//! written on the sheet, typed in boxes, and written back to the workbook when one is run. They
//! aren't part of the design, so changing them is no step to undo.

use ecad_spice::{Analysis, Scale, Setting, Tab, Workbook, netlist::is_analysis};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*};

use super::Circuit;
use crate::{
    editing::typed::new_box,
    widgets::{Seg, choice, refusal, rows::named, seg},
    workspace::Workspace,
};

const SCALES: [(Scale, &str); 3] = [
    (Scale::Decade, "Decade"),
    (Scale::Octave, "Octave"),
    (Scale::Linear, "Linear"),
];

impl Workspace {
    /// Reads the settings once for each project opened: the workbook's, or else the analysis on
    /// the sheet.
    pub(crate) fn circuit_follows_project(&mut self) {
        let path = self.design.demands.top_sheet.as_ref();
        let path = path.map(|top| Workbook::path(&top.with_extension("kicad_pro")));
        if path.is_some() && path == self.circuit.workbook {
            return;
        }
        let shown = self.circuit.shown;
        self.circuit = Circuit {
            shown,
            workbook: path.clone(),
            ..Circuit::default()
        };
        self.read_circuit_ways();
        if let Some(analysis) = self.sheet_analysis() {
            let at = analysis.index();
            (self.circuit.chosen, self.circuit.analyses[at]) = (at, analysis);
        }
        let Some(path) = path else { return };
        match Workbook::read(&path) {
            Ok(book) => {
                // The first tab is the one chosen, so it is put in last.
                for tab in book.tabs().into_iter().rev() {
                    let at = tab.analysis.index();
                    (self.circuit.analyses[at], self.circuit.plotted[at]) = (tab.analysis, tab.signals);
                    self.circuit.chosen = at;
                }
            }
            Err(why) => self.circuit.unread = Some(why),
        }
    }

    /// Writes the analysis and its signals to the front of the workbook, keeping the rest.
    pub(super) fn save_circuit_setup(&mut self, chosen: usize) -> Result<(), String> {
        let (Some(path), None) = (&self.circuit.workbook, &self.circuit.unread) else {
            return Ok(());
        };
        let mut book = Workbook::read(path)?;
        let tab = Tab {
            analysis: self.circuit.analyses[chosen].clone(),
            signals: self.circuit.plotted[chosen].clone(),
        };
        book.put(&tab);
        book.write(path)
            .map_err(|e| format!("Couldn't save {}: {e}", path.display()))
    }

    /// One row for each setting of the analysis chosen, and the choice of scale for AC.
    pub(super) fn circuit_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let chosen = self.circuit.chosen;
        let analysis = self.circuit.analysis().clone();
        let mut rows = vec![];
        if let Some(scale) = analysis.scale() {
            let on = SCALES.iter().position(|s| s.0 == scale);
            let names = SCALES.iter().map(|s| choice(s.1)).collect();
            let pick = seg(
                "ac scale",
                Seg::Wide,
                names,
                on,
                &self.theme,
                cx,
                move |this, i, _, cx| {
                    this.circuit.analyses[chosen].set_scale(SCALES[i].0);
                    cx.notify();
                },
            );
            rows.push(named(&self.theme, "Scale", div().child(pick)).into_any_element());
        }
        for (setting, typed) in analysis.settings() {
            rows.push(self.setting_row((chosen, setting), typed.to_owned(), window, cx));
        }
        rows
    }

    fn setting_row(
        &mut self,
        key: (usize, Setting),
        shown: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let analysis = &self.circuit.analyses[key.0];
        let (label, unit) = (analysis.label(key.1), analysis.unit(key.1));
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.setting_entered(key, leaving, window, cx)
        };
        let make = move |window: &mut Window, cx: &mut Context<Self>| new_box(label.into(), entered, window, cx);
        let theme = self.theme.clone();
        let boxes = &mut self.circuit.boxes;
        let hint = match key.1 {
            Setting::Output => "/out",
            Setting::Reference => "Ground",
            _ => "",
        };
        let body = boxes.show_in_row(&key, (shown, (hint, unit), key.0), make, &theme, window, cx);
        let body = div()
            .relative()
            .debug_selector(move || format!("circuit {label}"))
            .child(body)
            .children(refusal(boxes.wrong(&key), &theme));
        // The row's name is short; the box says the unit.
        named(&theme, format!("{:?}", key.1), body).into_any_element()
    }

    fn setting_entered(&mut self, key: (usize, Setting), leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, about)) = self.circuit.boxes.typed(&key, cx) else {
            return;
        };
        if words == shown {
            return self.circuit.boxes.fill(&key, shown, about, window, cx);
        }
        match self.circuit.analyses[key.0].set(key.1, &words) {
            Ok(()) => self.circuit.boxes.fill(&key, words, about, window, cx),
            Err(why) if leaving => {
                let label = self.circuit.analyses[key.0].label(key.1);
                self.flash(format!("{why} {label} wasn't changed."), cx);
                self.circuit.boxes.fill(&key, shown, about, window, cx);
            }
            Err(why) => self.circuit.boxes.refuse(&key, why),
        }
        cx.notify();
    }

    /// The first analysis written on a sheet, such as `.tran 1u 10m`.
    fn sheet_analysis(&self) -> Option<Analysis> {
        let texts = self.design.schematic.sheets.iter().flat_map(|sheet| sheet.texts.iter());
        let commands = texts.map(|text| text.text.trim()).filter(|text| is_analysis(text));
        commands.filter_map(|text| Analysis::read(text.lines().next()?)).next()
    }
}
