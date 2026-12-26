//! Turning solved values into answers.

use ecad_model::Board;
use rayon::prelude::*;

use super::building::Splits;
use super::network::{Network, Sheeted, Warmth};
use super::pin_currents::PinCurrent;
use super::worst::worst;
use super::{FINEST, HoleResult, LayerLoss, LoadResult, NOTHING, Power, SourceResult};
use crate::map::Map;
use crate::mesh::{CAUTION, Sheet, Xy, slope, stiffness, worst_squares};
use crate::setup::Setup;

/// Watts lost in the copper: a place in [`crate::stack::Stack::copper`], where on it, and how much.
pub(crate) type Lost = (usize, Xy, f64);

/// What the picture of a solved mesh is made of.
pub(crate) struct Solved {
    pub power: Power,
    /// Squares to split for a better answer.
    pub split: Splits,
    pub heat: Vec<Lost>,
    pub pins: Vec<PinCurrent>,
}

struct SheetResult {
    map: Map,
    watts: f64,
    /// Estimated error of each cell, in watts.
    errors: Vec<f64>,
    heat: Vec<Lost>,
}

impl Network {
    /// `x` is the drop of every value from its voltage at rest, and `amps` what each load draws.
    pub(crate) fn results(&self, board: &Board, setup: &Setup, x: &[f64], amps: &[f64], warm: &Warmth) -> Solved {
        let rest = self.at_rest(setup);
        let sheets: Vec<SheetResult> = self
            .sheets
            .par_iter()
            .map(|s| self.sheet_result(s, &rest, x, warm))
            .collect();
        let mut power = Power {
            sources: self.source_results(setup, &rest, x),
            loads: self.load_results(setup, &rest, x, amps),
            ..Default::default()
        };
        power.imbalance = imbalance(setup, &power.sources, amps);
        let mut heat = Vec::new();
        self.add_holes(x, warm, &mut power, &mut heat);

        let copper: f64 = sheets.iter().map(|s| s.watts).sum::<f64>();
        let wrong: f64 = sheets.iter().flat_map(|s| &s.errors).sum();
        power.loss = copper + power.hole_loss;
        power.error = if power.loss > 0.0 {
            CAUTION * wrong / power.loss
        } else {
            0.0
        };
        let split = self.squares_to_split(&sheets);
        for t in &self.ties {
            let drop = |i: u32| x[i as usize];
            let own: f64 = t.entries.iter().map(|&(i, j, g)| g * drop(i) * drop(j)).sum();
            let watts = own * self.strength(t, warm);
            power.loss += watts;
            heat.push((t.layer, t.at, watts));
        }
        let necks = setup.necks.iter();
        power.necks = necks.map(|n| self.across_neck(board, n, x, warm)).collect();
        for (s, r) in self.sheets.iter().zip(sheets) {
            power.layers.push(LayerLoss {
                net: s.net,
                layer: self.stack.copper[s.layer].id,
                watts: r.watts,
            });
            heat.extend(r.heat);
            power.maps.push(r.map);
        }
        power.worst = worst(board, &power);
        Solved {
            power,
            split,
            heat,
            pins: self.pin_currents(x, amps),
        }
    }

    fn sheet_result(&self, s: &Sheeted, rest: &[f64], x: &[f64], warm: &Warmth) -> SheetResult {
        let sheet = &s.sheet;
        let nodes = sheet.spread_out(&x[s.first..s.first + sheet.free]);
        let mut errors = sheet.roughness(&nodes);
        let mut heat = Vec::with_capacity(sheet.cells.len());
        let mut density = Vec::with_capacity(sheet.cells.len());
        let mut total = 0.0;
        let thick = self.stack.copper[s.layer].thickness;
        for (c, error) in sheet.cells.iter().zip(&mut errors) {
            let v = c.nodes.map(|n| nodes[n as usize]);
            let sq = sheet.square(c);
            let mid = [c.moments[1] / c.moments[0], c.moments[2] / c.moments[0]];
            let g = slope(v, mid).map(|g| g / sq.side);
            let at = sheet.middle(c);
            let sigma = self.sheet_siemens(s.layer, warm.at(s.layer, at));
            *error *= sigma;
            // Amps per metre of width, over the thickness, per square millimetre.
            density.push((sigma * g[0].hypot(g[1]) * 1e9 / thick * 1e-6) as f32);
            let k = stiffness(&c.moments);
            let watts: f64 = (0..4)
                .map(|a| v[a] * (0..4).map(|b| k[a][b] * v[b]).sum::<f64>())
                .sum::<f64>()
                * sigma;
            total += watts.max(0.0);
            heat.push((s.layer, at, watts.max(0.0)));
        }
        let volts = nodes.iter().map(|v| rest[s.first] + v).collect();
        let layer = self.stack.copper[s.layer].id;
        SheetResult {
            map: Map::new(layer, Some(s.net), sheet.clone(), volts, density),
            watts: total,
            errors,
            heat,
        }
    }

    fn source_results(&self, setup: &Setup, rest: &[f64], x: &[f64]) -> Vec<SourceResult> {
        let sources = setup.sources.iter().zip(&self.sources);
        sources
            .map(|(s, ends)| {
                let (still, drop) = (self.across(ends, rest), self.across(ends, x));
                SourceResult {
                    name: s.name.clone(),
                    amps: (s.volts - still - drop) / s.ohms.max(NOTHING),
                    volts: still + drop,
                }
            })
            .collect()
    }

    fn load_results(&self, setup: &Setup, rest: &[f64], x: &[f64], amps: &[f64]) -> Vec<LoadResult> {
        let volts_at = |c: &usize| rest[self.contacts[*c].node] + x[self.contacts[*c].node];
        let loads = self.loads.iter().zip(amps).enumerate();
        loads
            .map(|(i, (ends, &amps))| {
                let low = ends.from.iter().map(volts_at).fold(f64::MAX, f64::min);
                let high = ends.to.iter().map(volts_at).fold(f64::MIN, f64::max);
                LoadResult {
                    name: setup.loads.get(i).map_or(String::new(), |l| l.name.clone()),
                    amps,
                    volts: self.across(ends, rest) + self.across(ends, x),
                    worst_volts: low - if ends.to.is_empty() { 0.0 } else { high },
                    at: self.contacts[ends.from[0]].at,
                }
            })
            .collect()
    }

    /// Adds the current through every hole that joins layers, and the heat it makes.
    fn add_holes(&self, x: &[f64], warm: &Warmth, power: &mut Power, heat: &mut Vec<Lost>) {
        let plating = self.setup.copper.plating_um * 1e-6;
        for h in &self.holes {
            let mut most: f64 = 0.0;
            for w in h.nodes.windows(2) {
                let (upper, lower) = (w[0], w[1]);
                let celsius = warm.at(upper.0, h.middle());
                let drop = x[upper.1] - x[lower.1];
                let amps = drop / self.barrel(h, upper.0, lower.0, celsius).max(NOTHING);
                let watts = amps * drop;
                power.hole_loss += watts;
                most = most.max(amps.abs());
                heat.extend([upper.0, lower.0].map(|l| (l, h.middle(), watts / 2.0)));
            }
            if h.nodes.len() > 1 {
                power.holes.push(HoleResult {
                    at: h.at,
                    net: h.net,
                    via: h.via,
                    amps: most,
                    density: most / (h.section(plating) * 1e6),
                    drill_mm: h.drill * 1e-6,
                });
            }
        }
        power.holes.sort_by(|a, b| b.density.total_cmp(&a.density));
    }

    fn squares_to_split(&self, results: &[SheetResult]) -> Splits {
        let meshes = self.sheets.iter().zip(results);
        let meshes: Vec<(&Sheet, &[f64], f64)> = meshes.map(|(s, r)| (&*s.sheet, &r.errors[..], FINEST)).collect();
        let places = self.sheets.iter().map(|s| (s.net, s.layer));
        places
            .zip(worst_squares(&meshes))
            .filter(|(_, squares)| !squares.is_empty())
            .collect()
    }
}

/// Current in minus current out, as a share of the current.
fn imbalance(setup: &Setup, sources: &[SourceResult], amps: &[f64]) -> f64 {
    let drawn: f64 = amps.iter().sum();
    // Parts that only pass current on give nothing themselves.
    let real = setup.sources.iter().zip(sources).filter(|(s, _)| s.volts != 0.0);
    let given: f64 = real.map(|(_, r)| r.amps).sum();
    if drawn > 0.0 {
        (given - drawn).abs() / drawn
    } else {
        0.0
    }
}
