//! The keywords and tables of a file, in the order they come.
//!
//! Ported in part from KiCad's eeschema/sim/kibis/ibis_parser.cpp, whose keywords, subparameters and numbers it reads
//! the same way. That file is under this licence:
//!
//! Copyright (C) 2022 Fabien Corona f.corona<at>laposte.net
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! Redistribution and use in source and binary forms, with or without modification, are permitted provided that the
//! following conditions are met:
//!
//! 1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following
//!    disclaimer.
//! 2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the
//!    following disclaimer in the documentation and/or other materials provided with the distribution.
//! 3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote
//!    products derived from this software without specific prior written permission.
//!
//! THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES,
//! INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
//! DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
//! SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
//! SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY,
//! WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
//! OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

use super::lines::{Line, assigned, keyword, lines, number, words};
use super::{Component, Corners, Ibis, Kind, Model, Note, Pin, Ramp, Waveform};

const NA: Corners = [f64::NAN; 3];

/// Keywords that hold nothing a waveform needs, and are read past with what follows them.
const PASSED: &[&str] = &[
    "file_rev",
    "date",
    "source",
    "notes",
    "disclaimer",
    "copyright",
    "package_model",
    "pin_mapping",
    "diff_pin",
    "series_pin_mapping",
    "series_switch_groups",
    "die_supply_pads",
    "bus_label",
    "alternate_package_models",
    "end_alternate_package_models",
    "temperature_range",
    "external_reference",
    "receiver_thresholds",
    "driver_schedule",
    "add_submodel",
    "submodel_spec",
    "gnd_pulse_table",
    "power_pulse_table",
    "isso_pu",
    "isso_pd",
    "composite_current",
    "rgnd",
    "rpower",
    "rac",
    "cac",
    "ttgnd",
    "ttpower",
    "on",
    "off",
    "r_series",
    "l_series",
    "rl_series",
    "c_series",
    "lc_series",
    "rc_series",
    "series_current",
    "series_mosfet",
    "test_data",
    "test_load",
    "rising_waveform_near",
    "rising_waveform_far",
    "falling_waveform_near",
    "falling_waveform_far",
    "diff_rising_waveform_near",
    "diff_rising_waveform_far",
    "diff_falling_waveform_near",
    "diff_falling_waveform_far",
    "initial_delay",
    "model_data",
    "repeat_pin",
    "merged_pin",
    "pin_reference",
    "description",
    "oem",
    "number_of_sections",
    "number_of_pins",
    "pin_numbers",
    "resistance_matrix",
    "inductance_matrix",
    "capacitance_matrix",
    "bandwidth",
    "row",
    "end_model_data",
    "redriver_flow",
];

/// Keywords that open a block, each with the one that closes it. Nothing between them is read.
const BLOCKS: &[(&str, &str)] = &[
    ("define_package_model", "end_package_model"),
    ("begin_board_description", "end_board_description"),
    ("external_model", "end_external_model"),
    ("external_circuit", "end_external_circuit"),
    ("algorithmic_model", "end_algorithmic_model"),
    ("interconnect_model_set", "end_interconnect_model_set"),
    ("interconnect_model_group", "end_interconnect_model_group"),
    ("node_declarations", "end_node_declarations"),
    ("circuit_call", "end_circuit_call"),
    ("model_family", "end_model_family"),
];

/// Where in a file the reader is.
#[derive(Clone, Copy, PartialEq)]
enum Section {
    Header,
    Component,
    Model,
    /// A submodel, whose tables belong to no model of ours.
    Submodel,
    End,
}

/// What the lines after a keyword are.
#[derive(Clone, Copy, PartialEq)]
enum Rows {
    Passed,
    Subparameters,
    Package,
    /// The column of R_pin, L_pin and C_pin, if the table has them.
    Pins(Option<[usize; 3]>),
    Selector,
    /// Pullup, pulldown, power clamp or ground clamp.
    Table(usize),
    Waveform(bool),
    Ramp,
    ModelSpec,
}

struct Reader {
    ibis: Ibis,
    notes: Vec<Note>,
    section: Section,
    rows: Rows,
    /// The keyword that closes the block being read past.
    closing: Option<&'static str>,
    /// Whether the model being read gives its C_comp in parts.
    c_comp_split: bool,
    line: usize,
}

/// The file as it can be read, and what is odd in it.
pub(super) fn read(text: &str) -> (Ibis, Vec<Note>) {
    let mut reader = Reader {
        ibis: Ibis::default(),
        notes: vec![],
        section: Section::Header,
        rows: Rows::Passed,
        closing: None,
        c_comp_split: false,
        line: 0,
    };
    for Line { number, text } in lines(text) {
        reader.line = number;
        match keyword(text) {
            Some((name, rest)) => reader.keyword(&name, rest.trim()),
            None if text.trim().is_empty() || reader.closing.is_some() => {}
            None => reader.row(text.trim()),
        }
    }
    if reader.section != Section::End {
        reader.error("No [End]. The file may be cut short.".into());
    }
    (reader.ibis, reader.notes)
}

impl Reader {
    fn error(&mut self, text: String) {
        self.note(true, text);
    }

    fn note(&mut self, is_error: bool, text: String) {
        self.notes.push(Note {
            line: self.line,
            is_error,
            text,
        });
    }

    fn model(&mut self) -> &mut Model {
        self.ibis
            .models
            .last_mut()
            .expect("a model is begun before its section")
    }

    fn component(&mut self) -> &mut Component {
        self.ibis
            .components
            .last_mut()
            .expect("a component is begun before its section")
    }

    fn keyword(&mut self, name: &str, rest: &str) {
        if let Some(closing) = self.closing {
            if name == closing {
                self.closing = None;
            }
            return;
        }
        if self.section == Section::End {
            return;
        }
        self.rows = Rows::Passed;
        if let Some((_, closing)) = BLOCKS.iter().find(|(opening, _)| *opening == name) {
            self.closing = Some(closing);
            return;
        }
        match name {
            "ibis_ver" => self.ibis.version = rest.to_owned(),
            "file_name" => self.ibis.file_name = rest.to_owned(),
            "end" => self.section = Section::End,
            "component" => self.begin_component(rest),
            "model" => self.begin_model(rest),
            "model_selector" => {
                self.ibis.selectors.push((rest.to_owned(), vec![]));
                self.rows = Rows::Selector;
            }
            "submodel" => self.section = Section::Submodel,
            _ if self.section == Section::Component => self.component_keyword(name, rest),
            _ if self.section == Section::Model => self.model_keyword(name, rest),
            _ if self.section == Section::Submodel && is_model_keyword(name) => {}
            _ if PASSED.contains(&name) => {}
            _ => self.error(format!("Unknown keyword [{name}].")),
        }
    }

    fn begin_component(&mut self, name: &str) {
        self.ibis.components.push(Component {
            name: name.to_owned(),
            package: [NA; 3],
            ..Component::default()
        });
        self.section = Section::Component;
    }

    fn begin_model(&mut self, name: &str) {
        self.ibis.models.push(Model {
            name: name.to_owned(),
            kind: Kind::Unknown,
            c_comp: NA,
            voltage: NA,
            references: [NA; 4],
            vinl: NA,
            vinh: NA,
            vmeas: NA,
            vref: NA,
            rref: NA,
            cref: NA,
            ..Model::default()
        });
        self.section = Section::Model;
        self.rows = Rows::Subparameters;
        self.c_comp_split = false;
    }

    fn component_keyword(&mut self, name: &str, rest: &str) {
        match name {
            "manufacturer" => self.component().manufacturer = rest.to_owned(),
            "package" => self.rows = Rows::Package,
            "pin" => self.rows = Rows::Pins(pin_columns(rest)),
            _ if PASSED.contains(&name) => {}
            _ => self.error(format!("Unknown keyword [{name}] in a component.")),
        }
    }

    fn model_keyword(&mut self, name: &str, rest: &str) {
        let tables = ["pullup", "pulldown", "power_clamp", "gnd_clamp"];
        let references = [
            "pullup_reference",
            "pulldown_reference",
            "power_clamp_reference",
            "gnd_clamp_reference",
        ];
        if let Some(table) = tables.iter().position(|t| *t == name) {
            self.rows = Rows::Table(table);
        } else if let Some(reference) = references.iter().position(|r| *r == name) {
            let corners = self.corners(rest);
            self.model().references[reference] = corners;
        } else if name == "voltage_range" {
            let corners = self.corners(rest);
            self.model().voltage = corners;
        } else if let Some(is_rising) = [("rising_waveform", true), ("falling_waveform", false)]
            .into_iter()
            .find_map(|(word, rising)| (word == name).then_some(rising))
        {
            let waveform = Waveform {
                v_fixture: NA,
                ..Waveform::default()
            };
            let model = self.model();
            if is_rising {
                &mut model.rising
            } else {
                &mut model.falling
            }
            .push(waveform);
            self.rows = Rows::Waveform(is_rising);
        } else if name == "ramp" {
            self.model().ramp = Some(Ramp {
                r_load: 50.0,
                ..Ramp::default()
            });
            self.rows = Rows::Ramp;
        } else if name == "model_spec" {
            self.rows = Rows::ModelSpec;
        } else if !PASSED.contains(&name) {
            self.error(format!("Unknown keyword [{name}] in a model."));
        }
    }

    fn row(&mut self, text: &str) {
        match self.rows {
            Rows::Passed => {}
            Rows::Subparameters => self.subparameter(text),
            Rows::Package => self.package_row(text),
            Rows::Pins(columns) => self.pin_row(text, columns),
            Rows::Selector => self.selector_row(text),
            Rows::Table(table) => self.table_row(text, table),
            Rows::Waveform(is_rising) => self.waveform_row(text, is_rising),
            Rows::Ramp => self.ramp_row(text),
            Rows::ModelSpec => self.model_spec_row(text),
        }
    }

    /// Three figures at the start of a text, or as many as there are.
    fn corners(&mut self, text: &str) -> Corners {
        let words = words(text);
        let mut out = NA;
        for (at, word) in words.iter().take(3).enumerate() {
            match number(word) {
                Some(value) => out[at] = value,
                None => self.error(format!("“{word}” isn't a number.")),
            }
        }
        if words.is_empty() || out[0].is_nan() {
            self.error("No typical figure.".into());
        }
        out
    }

    fn figure(&mut self, word: &str) -> f64 {
        number(word).unwrap_or_else(|| {
            self.error(format!("“{word}” isn't a number."));
            f64::NAN
        })
    }
}

/// Where the columns R_pin, L_pin and C_pin are in a [Pin] table, from its first line.
fn pin_columns(heading: &str) -> Option<[usize; 3]> {
    let words: Vec<String> = words(heading).iter().map(|w| w.to_ascii_lowercase()).collect();
    let at = |name: &str| words.iter().position(|w| w == name).map(|i| i + 1);
    Some([at("r_pin")?, at("l_pin")?, at("c_pin")?])
}

/// Whether a keyword holds a part of a model, which a submodel may hold too.
fn is_model_keyword(name: &str) -> bool {
    let own = [
        "pullup",
        "pulldown",
        "power_clamp",
        "gnd_clamp",
        "rising_waveform",
        "falling_waveform",
        "ramp",
        "voltage_range",
    ];
    own.contains(&name) || PASSED.contains(&name)
}

impl Reader {
    fn subparameter(&mut self, text: &str) {
        let words = words(text);
        let Some(&first) = words.first() else { return };
        let name = first.to_ascii_lowercase();
        let value = |name: &str| assigned(text, name);
        if name == "model_type" {
            let kind = words.get(1).map(|w| kind(w));
            match kind {
                Some(Some(kind)) => self.model().kind = kind,
                _ => self.error(format!("Unknown Model_type “{}”.", words.get(1).unwrap_or(&""))),
            }
        } else if name == "polarity" {
            self.model().is_inverting = words.get(1).is_some_and(|w| w.eq_ignore_ascii_case("inverting"));
        } else if name.starts_with("c_comp") {
            let corners = self.corners(&words[1..].join(" "));
            let is_part = name != "c_comp";
            // C_comp_pullup and the like are parts of one capacitance, and say more than C_comp.
            if is_part && !self.c_comp_split {
                self.model().c_comp = [0.0; 3];
            }
            let c_comp = &mut self
                .ibis
                .models
                .last_mut()
                .expect("a model is begun before its section")
                .c_comp;
            match (is_part, self.c_comp_split) {
                (true, _) => (0..3).for_each(|i| c_comp[i] += super::Corner::ALL[i].of(corners)),
                (false, false) => *c_comp = corners,
                (false, true) => {}
            }
            self.c_comp_split |= is_part;
        } else if let Some((at, found)) = ["vinl", "vinh", "vmeas", "vref", "rref", "cref"]
            .iter()
            .enumerate()
            .find_map(|(at, name)| Some((at, value(name)?)))
        {
            let figure = self.figure(found.split_whitespace().next().unwrap_or(""));
            *self.threshold(at) = [figure; 3];
        }
    }

    /// Vinl, Vinh, Vmeas, Vref, Rref or Cref, by their place in that list.
    fn threshold(&mut self, at: usize) -> &mut Corners {
        let model = self.model();
        match at {
            0 => &mut model.vinl,
            1 => &mut model.vinh,
            2 => &mut model.vmeas,
            3 => &mut model.vref,
            4 => &mut model.rref,
            _ => &mut model.cref,
        }
    }

    fn model_spec_row(&mut self, text: &str) {
        let words = words(text);
        let names = ["vinl", "vinh", "vmeas", "vref", "rref", "cref"];
        let Some(at) = words
            .first()
            .and_then(|w| names.iter().position(|n| w.eq_ignore_ascii_case(n)))
        else {
            return;
        };
        let corners = self.corners(&words[1..].join(" "));
        *self.threshold(at) = corners;
    }

    fn package_row(&mut self, text: &str) {
        let words = words(text);
        let at = ["r_pkg", "l_pkg", "c_pkg"]
            .iter()
            .position(|name| words.first().is_some_and(|w| w.eq_ignore_ascii_case(name)));
        match at {
            Some(at) => {
                let corners = self.corners(&words[1..].join(" "));
                self.component().package[at] = corners;
            }
            None => self.error(format!(
                "A [Package] row begins with R_pkg, L_pkg or C_pkg, not “{text}”."
            )),
        }
    }

    fn pin_row(&mut self, text: &str, columns: Option<[usize; 3]>) {
        let words = words(text);
        if words.len() < 3 {
            self.error(format!("A [Pin] row needs a pin, a signal and a model: “{text}”."));
            return;
        }
        let mut package = [f64::NAN; 3];
        if let Some(columns) = columns.filter(|_| words.len() > 3) {
            for (at, column) in columns.into_iter().enumerate() {
                match words.get(column) {
                    Some(word) => package[at] = self.figure(word),
                    None => self.error(format!("A [Pin] row is missing its R, L or C: “{text}”.")),
                }
            }
        }
        self.component().pins.push(Pin {
            number: words[0].to_owned(),
            signal: words[1].to_owned(),
            model: words[2].to_owned(),
            package,
        });
    }

    fn selector_row(&mut self, text: &str) {
        if let (Some(name), Some((_, models))) = (words(text).first(), self.ibis.selectors.last_mut()) {
            models.push((*name).to_owned());
        }
    }

    fn table_row(&mut self, text: &str, table: usize) {
        let words = words(text);
        if words.len() != 4 {
            self.error(format!("An I-V row has a voltage and three currents: “{text}”."));
            return;
        }
        let volts = self.figure(words[0]);
        let currents = self.corners(&words[1..].join(" "));
        let model = self.model();
        let table = match table {
            0 => &mut model.pullup,
            1 => &mut model.pulldown,
            2 => &mut model.power_clamp,
            _ => &mut model.gnd_clamp,
        };
        table.push((volts, currents));
    }
}

/// A Model_type, as IBIS spells it.
fn kind(word: &str) -> Option<Kind> {
    let word = word.to_ascii_lowercase();
    Some(match word.as_str() {
        "input" => Kind::Input,
        "output" => Kind::Output,
        "i/o" => Kind::InputOutput,
        "3-state" => Kind::ThreeState,
        "open_drain" | "open_sink" => Kind::OpenDrain,
        "i/o_open_drain" | "i/o_open_sink" => Kind::InputOutputOpenDrain,
        "open_source" => Kind::OpenSource,
        "i/o_open_source" => Kind::InputOutputOpenSource,
        "terminator" => Kind::Terminator,
        "input_ecl" | "output_ecl" | "i/o_ecl" | "3-state_ecl" | "series" | "series_switch" | "input_diff"
        | "output_diff" | "i/o_diff" | "3-state_diff" => Kind::Other,
        _ => return None,
    })
}

impl Reader {
    fn waveform_row(&mut self, text: &str, is_rising: bool) {
        let fixtures = [
            "r_fixture",
            "v_fixture",
            "v_fixture_min",
            "v_fixture_max",
            "l_fixture",
            "c_fixture",
            "r_dut",
            "l_dut",
            "c_dut",
        ];
        let found = fixtures
            .iter()
            .enumerate()
            .find_map(|(at, name)| Some((at, assigned(text, name)?)));
        if let Some((at, value)) = found {
            let value = self.figure(value.split_whitespace().next().unwrap_or(""));
            let waveform = self.waveform(is_rising);
            match at {
                0 => waveform.r_fixture = value,
                1..=3 => waveform.v_fixture[at - 1] = value,
                4 => waveform.l_fixture = value,
                5 => waveform.c_fixture = value,
                _ => waveform.dut[at - 6] = value,
            }
            return;
        }
        let words = words(text);
        if words.len() != 4 {
            self.error(format!("A V-T row has a time and three voltages: “{text}”."));
            return;
        }
        let seconds = self.figure(words[0]);
        let volts = self.corners(&words[1..].join(" "));
        self.waveform(is_rising).rows.push((seconds, volts));
    }

    fn waveform(&mut self, is_rising: bool) -> &mut Waveform {
        let model = self.model();
        let all = if is_rising {
            &mut model.rising
        } else {
            &mut model.falling
        };
        all.last_mut().expect("a waveform is begun before its rows")
    }

    fn ramp_row(&mut self, text: &str) {
        if let Some(value) = assigned(text, "r_load") {
            let value = self.figure(value);
            if let Some(ramp) = &mut self.model().ramp {
                ramp.r_load = value;
            }
            return;
        }
        let words = words(text);
        let is_rising = match words.first().map(|w| w.to_ascii_lowercase()) {
            Some(w) if w == "dv/dt_r" => true,
            Some(w) if w == "dv/dt_f" => false,
            _ => return self.error(format!("A [Ramp] row is dV/dt_r, dV/dt_f or R_load: “{text}”.")),
        };
        let mut slopes = [(f64::NAN, f64::NAN); 3];
        for (at, word) in words.iter().skip(1).take(3).enumerate() {
            slopes[at] = match word.split_once('/') {
                Some((volts, seconds)) => (self.figure(volts), self.figure(seconds)),
                None if word.eq_ignore_ascii_case("NA") => (f64::NAN, f64::NAN),
                None => {
                    self.error(format!("“{word}” isn't a dV/dt such as 1.2/0.5n."));
                    (f64::NAN, f64::NAN)
                }
            };
        }
        if let Some(ramp) = &mut self.model().ramp {
            *if is_rising { &mut ramp.rising } else { &mut ramp.falling } = slopes;
        }
    }
}
