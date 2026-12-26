//! Cables at the pads of parts. Each `wire` takes heat from its pin, or gives some when its own current warms it.

use std::collections::HashSet;

use ecad_model::{Board, Footprint, PadKind};

use super::CableResult;
use super::building::Builder;
use super::model::{CABLE, Face, Model};
use super::network::soldered;
use super::parts::pads_on;
use super::solving::Cooling;
use super::wire::Wire;
use crate::power::{PinCurrent, find_part};
use crate::setup::{Cable, Setup};
use crate::{Failure, Problem};

/// The end of one wire on the board.
pub(super) struct Lead {
    /// Which cable of the setup it belongs to.
    cable: usize,
    pad: String,
    pub value: usize,
    /// Its place among the faces.
    face: usize,
    wire: Wire,
    amps: f64,
    /// Kelvin above the room at which its own current keeps it far from the board.
    far: f64,
}

impl Builder<'_> {
    /// Adds the cables, with a value of its own for the end of each wire. What they carry comes later.
    pub(super) fn add_cables(&mut self, board: &Board) -> Result<Vec<Lead>, Failure> {
        let mut leads = Vec::new();
        for (i, cable) in self.setup.cables.iter().enumerate() {
            let part = &cable.part;
            let fp = find_part(board, part).ok_or_else(|| {
                problem(format!(
                    "This board has no part called {part}. Take its cable off, or give it to another part."
                ))
            })?;
            let mut found = false;
            for pad in pins(fp, cable)? {
                let rings = pads_on(fp, &self.shape.stack, |p| *p.number == *pad);
                let under = self.all_lumps(&rings);
                let m2: f64 = under.iter().map(|u| u.1).sum();
                if m2 <= 0.0 {
                    continue;
                }
                found = true;
                let node = self.add_value();
                self.join(node, &under, soldered(m2));
                leads.push(Lead {
                    cable: i,
                    pad,
                    value: node as usize,
                    face: self.faces.len(),
                    wire: Wire::default(),
                    amps: 0.0,
                    far: 0.0,
                });
                self.faces.push(Face {
                    value: node,
                    m2: 1.0,
                    inner: 0.0,
                    way: CABLE,
                });
            }
            if !found {
                return Err(problem(format!(
                    "The pads of {part} hold no copper, so its cable has nothing to cool."
                )));
            }
        }
        Ok(leads)
    }
}

/// What KiCad's libraries call a pad that only holds the part to the board.
const MOUNT: &str = "MP";

/// The numbers of the pads that have a wire.
fn pins(fp: &Footprint, cable: &Cable) -> Result<Vec<String>, Failure> {
    let there = fp.pads.iter().filter(|p| p.kind != PadKind::Unplated);
    let there: Vec<String> = there.map(|p| p.number.to_string()).collect();
    if let Some(pad) = cable.pads.iter().find(|p| !there.contains(p)) {
        let part = &cable.part;
        return Err(problem(format!(
            "{part} has no pad {pad} for its cable. Give the pins again."
        )));
    }
    let wanted = |p: &String| cable.pads.contains(p) || (cable.pads.is_empty() && !p.is_empty() && p != MOUNT);
    let mut seen = HashSet::new();
    let pins = there.into_iter().filter(wanted);
    Ok(pins.filter(|p| seen.insert(p.clone())).collect())
}

fn problem(text: String) -> Failure {
    Failure::Problems(vec![Problem::new(text)])
}

impl Model {
    /// Takes the sizes of the cables from the setup, and what they carry from the currents through the pins.
    pub(crate) fn load_cables(&mut self, setup: &Setup, currents: &[PinCurrent]) -> Result<(), Failure> {
        for lead in &mut self.leads {
            let cable = &setup.cables[lead.cable];
            let own = |p: &&PinCurrent| p.part == cable.part && p.pad == lead.pad;
            let known = currents.iter().filter(own).map(|p| p.amps).reduce(|a, b| a + b);
            lead.wire = Wire::new(cable);
            lead.amps = known.or(cable.amps).unwrap_or(0.0).abs();
            lead.far = lead.wire.far(&setup.air, lead.amps).ok_or_else(|| {
                problem(format!(
                    "The cable at {} is far too thin for {:.1} A. Give it a larger size.",
                    cable.part, lead.amps
                ))
            })?;
        }
        Ok(())
    }

    /// What the wire behind a face takes, beside what its own current brings.
    pub(super) fn wire_takes(&self, face: &Face, setup: &Setup, rise: &[f64]) -> Cooling {
        let lead = self.leads.iter().find(|l| l.value == face.value as usize);
        lead.map_or(Cooling::default(), |l| {
            let each = l.wire.takes(&setup.air, l.amps, l.far, rise[l.value]);
            Cooling {
                each,
                back: each * l.far,
            }
        })
    }

    /// Whether a face is the end of a wire whose size is a guess.
    pub(super) fn is_guessed(&self, face: &Face, setup: &Setup) -> bool {
        let lead = self.leads.iter().find(|l| l.value == face.value as usize);
        face.way == CABLE && lead.is_some_and(|l| setup.cables[l.cable].guessed)
    }

    /// What each cable does, in the order of the setup.
    pub(super) fn cable_results(&self, setup: &Setup, cooling: &[Cooling], rise: &[f64]) -> Vec<CableResult> {
        let one = |(i, cable): (usize, &Cable)| {
            let mut result = CableResult {
                part: cable.part.clone(),
                watts: 0.0,
                amps: 0.0,
                end: setup.air.ambient_c,
                far: setup.air.ambient_c,
            };
            for lead in self.leads.iter().filter(|l| l.cable == i) {
                result.watts += cooling[lead.face].watts(rise[lead.value]);
                result.amps = result.amps.max(lead.amps);
                result.end = result.end.max(setup.air.ambient_c + rise[lead.value]);
                result.far = result.far.max(setup.air.ambient_c + lead.far);
            }
            result
        };
        setup.cables.iter().enumerate().map(one).collect()
    }
}
