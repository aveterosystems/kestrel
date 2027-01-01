//! The rows of a file: subparameters, thresholds, the package, pins, and the I-V and V-T tables.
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

use super::super::lines::{assigned, words};
use super::super::{Corner, Kind, Pin};
use super::*;

impl Reader {
    pub(super) fn subparameter(&mut self, text: &str) {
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
                (true, _) => (0..3).for_each(|i| c_comp[i] += Corner::ALL[i].of(corners)),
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

    pub(super) fn model_spec_row(&mut self, text: &str) {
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

    pub(super) fn package_row(&mut self, text: &str) {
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

    pub(super) fn pin_row(&mut self, text: &str, columns: Option<[usize; 3]>) {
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

    pub(super) fn selector_row(&mut self, text: &str) {
        if let (Some(name), Some((_, models))) = (words(text).first(), self.ibis.selectors.last_mut()) {
            models.push((*name).to_owned());
        }
    }

    pub(super) fn table_row(&mut self, text: &str, table: usize) {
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
    pub(super) fn waveform_row(&mut self, text: &str, is_rising: bool) {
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

    pub(super) fn ramp_row(&mut self, text: &str) {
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
