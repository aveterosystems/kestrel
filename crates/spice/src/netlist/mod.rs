//! A SPICE netlist of a whole schematic, as KiCad writes it.
//!
//! Ported from KiCad: eeschema/netlist_exporters/netlist_exporter_spice.cpp.
//! Copyright (C) 1992-2013 jp.charras at wanadoo.fr
//! Copyright (C) 2013 SoftPLC Corporation, Dick Hollenbeck <dick@softplc.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! - `parts`: the parts of every sheet with the nets of their pins.
//! - `names`: net names as ngspice reads them.
//! - `directives`: the SPICE written as text on the sheets.

mod directives;
mod names;
mod parts;

use std::collections::HashSet;

use ecad_model::Schematic;
use ecad_nets::{Nets, Owner, Page};

pub use directives::{is_analysis, is_directive};
pub use names::spice_name;

use crate::library::Project;
use crate::model::{Element, Libraries, build};

/// What the circuit is in SPICE: its parts, the libraries they need and the directives on its
/// sheets, with what is wrong with any part.
#[derive(Clone, Debug, Default)]
pub struct Netlist {
    pub elements: Vec<Element>,
    /// The library files, as `.include` takes them.
    pub includes: Vec<String>,
    /// Texts of the sheets that are SPICE directives, in order.
    pub directives: Vec<String>,
    pub problems: Vec<PartProblem>,
}

/// Something wrong with the model of one part.
#[derive(Clone, Debug, PartialEq)]
pub struct PartProblem {
    pub reference: String,
    /// The use of the sheet and the place of the symbol on it.
    pub instance: u32,
    pub symbol: u32,
    pub text: String,
    /// Simulation can't go on with it: it has no model, or one this program doesn't write.
    pub stops: bool,
}

impl Netlist {
    /// Reads the models of every part that takes part in simulation, and the libraries they name.
    pub fn read(schematic: &Schematic, nets: &Nets, project: &Project) -> Self {
        let mut libraries = Libraries::new(project.clone());
        let mut netlist = Self {
            directives: directives_of(schematic),
            ..Self::default()
        };
        let mut unconnected = 1;
        let mut names = HashSet::new();
        // As KiCad does, a part whose model is switched off is left out as if excluded.
        // Apart from those included, as KiCad migrates old fields with libraries of its own.
        let mut migrating = Libraries::new(project.clone());
        let parts = parts::parts(schematic, nets, &mut migrating);
        for part in parts.into_iter().filter(|p| p.fields.enabled) {
            let numbers: Vec<String> = part.pins.iter().map(|p| p.0.clone()).collect();
            let mut problems = vec![];
            let model = build(&part.fields, &part.library_pins, &mut libraries, &mut problems);
            let problem = |text: String, stops: bool| PartProblem {
                reference: part.fields.reference.clone(),
                instance: part.instance,
                symbol: part.symbol,
                text,
                stops,
            };
            netlist.problems.extend(
                problems
                    .into_iter()
                    .map(|text| problem(format!("{}: {text}", part.fields.reference), false)),
            );
            if !model.is_usable() && model.enabled {
                netlist
                    .problems
                    .push(problem(unusable(&model, &part.fields.reference), true));
            }
            if let Some(raw) = model.raw.as_ref().filter(|r| !r.library.is_empty()) {
                netlist.includes.push(project.expand(&raw.library).replace('\\', "/"));
            }
            let nets: Vec<String> = part.pins.iter().map(|p| spice_name(&p.1, &mut unconnected)).collect();
            let mut element = Element {
                reference: part.fields.reference.clone(),
                pin_numbers: numbers,
                nets,
                model,
                model_name: String::new(),
                tolerance: crate::runs::written(&part.fields.tolerance, &part.fields.value),
            };
            element.model_name = unique(element.proposed_model_name(), element.needs_model_line(), &mut names);
            netlist.elements.push(element);
        }
        let libraries: Vec<String> = libraries
            .included()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect();
        netlist.includes.splice(0..0, libraries);
        netlist.includes.dedup();
        netlist
    }

    /// The netlist as text. With an analysis, it replaces those the sheets ask for, and every
    /// voltage and current is kept.
    pub fn text(&self, analysis: Option<&str>) -> String {
        let mut out = String::from(".title KiCad schematic\n");
        for path in &self.includes {
            out += &format!(".include \"{path}\"\n");
        }
        let enabled = || self.elements.iter().filter(|e| e.model.enabled);
        for element in enabled() {
            out += &element.model_line();
        }
        if !self.elements.is_empty() {
            // As KiCad's simulator asks by default: every voltage, and the current through every part.
            if analysis.is_some() {
                out += ".save all\n.probe alli\n";
            }
            for directive in &self.directives {
                match analysis {
                    None => out += directive,
                    // Only the analysis gives way to the one chosen; options written with it stay.
                    Some(_) => {
                        let kept: Vec<&str> = directive.lines().filter(|line| !is_analysis(line.trim())).collect();
                        if kept.is_empty() {
                            continue;
                        }
                        out += &kept.join("\n");
                    }
                }
                out.push('\n');
            }
            if let Some(analysis) = analysis {
                out += analysis;
                out.push('\n');
            }
        }
        for element in enabled() {
            out += &element.item_line();
        }
        out + ".end\n"
    }

    /// The analysis the sheets ask for, such as `.tran 1u 10m`, if one does.
    pub fn sheet_analysis(&self) -> Option<&str> {
        self.directives
            .iter()
            .find(|d| is_analysis(d))
            .map(|d| d.lines().next().unwrap_or(d).trim())
    }

    /// The signal of one of ngspice's vectors as KiCad names it, with the case of the schematic:
    /// `v(/out)` is `V(/Out)`, `i(r1)` is `I(R1)`. Others, such as `v-sweep`, stay as they are.
    pub fn signal(&self, vector: &str) -> String {
        let Some(inside) = vector
            .get(2..vector.len().saturating_sub(1))
            .filter(|_| vector.ends_with(')'))
        else {
            return vector.to_owned();
        };
        let names: Vec<&str> = match &vector[..2] {
            "v(" => self
                .elements
                .iter()
                .flat_map(|e| e.nets.iter().map(String::as_str))
                .collect(),
            "i(" => self.elements.iter().map(|e| e.reference.as_str()).collect(),
            _ => return vector.to_owned(),
        };
        let named = names
            .into_iter()
            .find(|n| n.eq_ignore_ascii_case(inside))
            .map(str::to_owned);
        format!(
            "{}({})",
            vector[..1].to_uppercase(),
            named.unwrap_or_else(|| inside.to_owned())
        )
    }

    /// Whether ngspice can be asked about it: no part stops it.
    pub fn is_ready(&self) -> bool {
        !self.problems.iter().any(|p| p.stops)
    }
}

/// What to tell the user of a part that cannot be simulated.
fn unusable(model: &crate::model::Model, reference: &str) -> String {
    use crate::model::Kind;
    match model.kind.map(|k| k.kind) {
        Some(Kind::Mutual) => format!("{reference}: coupled inductors aren't simulated yet."),
        Some(Kind::Xspice) => format!("{reference}: XSPICE code models aren't simulated yet."),
        Some(Kind::Ibis) => format!("{reference}: IBIS models aren't simulated yet."),
        _ => format!("{reference} has no simulation model. Give it one, or exclude it from simulation."),
    }
}

/// A model name no other `.model` line has: `__R1`, then `__R1#1`.
fn unique(proposed: String, has_line: bool, names: &mut HashSet<String>) -> String {
    if !has_line {
        return proposed;
    }
    let mut name = proposed.clone();
    let mut count = 1;
    while !names.insert(name.clone()) {
        name = format!("{proposed}#{count}");
        count += 1;
    }
    name
}

/// The texts of every sheet that are SPICE directives, with their variables filled in.
fn directives_of(schematic: &Schematic) -> Vec<String> {
    let mut found = vec![];
    for instance in 0..schematic.instances.len() {
        let Some(page) = Page::new(schematic, instance) else {
            continue;
        };
        for text in page.sheet().texts.iter() {
            let shown = page.shown(Owner::Sheet, &text.text);
            if is_directive(&shown) {
                found.push(shown.into_owned());
            }
        }
    }
    found
}
