//! Turning solved values into answers.

use std::collections::HashSet;

use ecad_model::Point;
use rayon::prelude::*;

use super::doubt::Doubt;
use super::model::{CASE, Face, Heated, Inside, Model};
use super::shape::Shape;
use super::shares::spread_at;
use super::solving::{Cooling, State};
use super::{COPPER, FINEST, Heat, HotPlace, PartResult};
use crate::map::Map;
use crate::mesh::{CAUTION, Key, Sheet, worst_squares};
use crate::power::Lost;
use crate::setup::{PartHeat, Setup};

impl Model {
    /// Turns the solved values into answers, with the squares to split for better ones: by copper
    /// layer, and last the laminate.
    pub(crate) fn results(
        &self,
        setup: &Setup,
        shape: &Shape,
        copper: &[Lost],
        cooling: &[Cooling],
        state: &State,
        doubt: &Doubt,
    ) -> (Heat, Vec<HashSet<Key>>) {
        let ambient = setup.air.ambient_c;
        let mut heat = Heat {
            from_parts: setup.parts.iter().map(|p| p.watts).sum(),
            // An empty sum is minus zero, which would be shown as such.
            from_copper: copper.iter().map(|c| c.2).sum::<f64>() + 0.0,
            ..Default::default()
        };
        for (f, c) in self.faces.iter().zip(cooling) {
            heat.out[f.way] += c.watts(state.rise[f.value as usize]);
        }
        heat.cables = self.cable_results(setup, cooling, &state.rise);
        let brought: f64 = heat.cables.iter().map(|c| (-c.watts).max(0.0)).sum();
        let given = heat.from_parts + heat.from_copper;
        if given > 0.0 {
            heat.imbalance = (heat.out.iter().sum::<f64>() - given).abs() / (given + brought);
        }
        let sheets: Vec<(&Sheet, usize)> = self.sheets().collect();
        let nodes: Vec<Vec<f64>> = sheets
            .par_iter()
            .map(|&s| s.0.spread_out(self.part_of(s, &state.rise)))
            .collect();
        let errors = self.errors(setup, shape, &nodes);
        // What the mesh misses, against the heat times the temperature rise it causes.
        let pushed = self.push(setup, copper);
        let work: f64 = pushed.iter().zip(&state.rise).map(|(b, t)| b * t).sum();
        if work > 0.0 {
            heat.error = CAUTION * errors.iter().flatten().sum::<f64>() / work;
        }
        let within = |values: &[(u32, f64)]| doubt.share(&state.rise, values).hypot(heat.error);
        let part = |(p, set): (&Heated, &PartHeat)| {
            let chip = |i: &Inside| Some(ambient + state.rise[i.value] + set.watts * i.to_chip?);
            let junction = p.inside.as_ref().and_then(chip);
            PartResult {
                top: self
                    .top_of(p, set, junction.map(|t| t - ambient), &state.rise, cooling)
                    .map(|t| ambient + t),
                junction,
                ..part_result(p, &state.rise, ambient, within)
            }
        };
        heat.parts = self.parts.iter().zip(&setup.parts).map(part).collect();
        let foils = self.copper.iter().map(|s| (&*s.0, FINEST[0]));
        let meshes = foils.chain([(&*self.board.0, FINEST[1])]).zip(&errors);
        let meshes: Vec<_> = meshes.map(|((s, finest), e)| (s, &e[..], finest)).collect();
        heat.maps = self.maps(shape, &nodes, ambient);
        heat.hottest = self.hottest(&heat.maps);
        for h in &mut heat.hottest {
            h.within = within(&self.around(shape, h)) * (h.celsius - ambient);
        }
        (heat, worst_squares(&meshes))
    }

    /// The estimated error of each square: by copper layer, and last that of all laminate planes
    /// together. `nodes` holds the values at the corners of every sheet.
    fn errors(&self, setup: &Setup, shape: &Shape, nodes: &[Vec<f64>]) -> Vec<Vec<f64>> {
        let layers = self.copper.len();
        let conduct = |i: usize| match i.checked_sub(layers) {
            None => COPPER * shape.stack.copper[i].thickness,
            Some(p) => setup.laminate.along * 2.0 * self.planes.all[p].half,
        };
        let sheets: Vec<(&Sheet, usize)> = self.sheets().collect();
        let mut errors: Vec<Vec<f64>> = sheets
            .par_iter()
            .zip(nodes)
            .enumerate()
            .map(|(i, ((s, _), nodes))| s.roughness(nodes).into_iter().map(|e| e * conduct(i)).collect())
            .collect();
        let mut laminate = vec![0.0; self.board.0.cells.len()];
        for e in errors.drain(layers..) {
            laminate.iter_mut().zip(e).for_each(|(a, b)| *a += b);
        }
        errors.push(laminate);
        errors
    }

    /// For each copper layer the board at its depth, and then the copper itself.
    fn maps(&self, shape: &Shape, nodes: &[Vec<f64>], ambient: f64) -> Vec<Map> {
        let (copper, laminate) = nodes.split_at(self.copper.len());
        let mut maps = Vec::new();
        for (l, (s, _)) in self.copper.iter().enumerate() {
            let id = shape.stack.copper[l].id;
            // The board at this depth lies between the planes on either side of it.
            let beside = [self.planes.above[l], self.planes.below[l]].into_iter().flatten();
            let beside: Vec<(f64, &Vec<f64>)> = beside.map(|p| (1.0 / self.planes.all[p].half, &laminate[p])).collect();
            let all: f64 = beside.iter().map(|b| b.0).sum();
            let mix = |n: usize| ambient + beside.iter().map(|(w, v)| w * v[n]).sum::<f64>() / all;
            if !beside.is_empty() {
                let celsius = (0..self.board.0.nodes()).map(mix).collect();
                maps.push(Map::new(id, None, self.board.0.clone(), celsius, vec![]));
            }
            let celsius = copper[l].iter().map(|v| ambient + v).collect();
            maps.push(Map::new(id, None, s.clone(), celsius, vec![]));
        }
        maps
    }

    /// The rise of the top of a part's body. The data sheet's figure from the chip to the middle of the top is for all the
    /// heat that goes that way, which is what the body sheds. Without it, it is that of the body on average.
    fn top_of(
        &self,
        part: &Heated,
        set: &PartHeat,
        chip: Option<f64>,
        rise: &[f64],
        cooling: &[Cooling],
    ) -> Option<f64> {
        let inside = part.inside.as_ref()?;
        inside.case.as_ref()?;
        let own = |f: &Face| f.way == CASE && f.value as usize == inside.value;
        let face = self.faces.iter().position(own)?;
        let shed = cooling[face].watts(rise[inside.value]);
        let from_chip = chip.zip(set.junction_to_case).map(|(chip, ohms)| chip - ohms * shed);
        Some(from_chip.unwrap_or(rise[inside.value]))
    }

    /// The values around a hot place: those of the copper there, or of the laminate beside its layer.
    fn around(&self, shape: &Shape, hot: &HotPlace) -> Vec<(u32, f64)> {
        let at = [hot.at.x as f64, hot.at.y as f64];
        let layer = shape.stack.copper.iter().position(|c| c.id == hot.layer).unwrap_or(0);
        let (copper, first) = &self.copper[layer];
        let (sheet, first) = match self.planes.above[layer].or(self.planes.below[layer]) {
            Some(plane) if copper.find(at).is_none() => (&self.board.0, self.board.1 + plane * self.board.0.free),
            _ => (copper, *first),
        };
        let values = spread_at(sheet, at).into_iter();
        values.map(|(i, w)| (first as u32 + i, w)).collect()
    }

    /// The hottest places, a tenth of the board apart.
    fn hottest(&self, maps: &[Map]) -> Vec<HotPlace> {
        const MOST: usize = 5;
        let mut spots: Vec<HotPlace> = Vec::new();
        for map in maps {
            let mut own: Vec<HotPlace> = map
                .squares()
                .map(|s| HotPlace {
                    at: Point::new((s.min[0] + s.side / 2.0) as i64, (s.min[1] + s.side / 2.0) as i64),
                    layer: map.layer,
                    celsius: s.values.iter().sum::<f64>() / 4.0,
                    within: 0.0,
                })
                .collect();
            own.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
            spots.extend(own.into_iter().take(2000));
        }
        spots.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
        let mut out: Vec<HotPlace> = Vec::new();
        for s in spots {
            if out.len() < MOST && out.iter().all(|h| h.at.distance(s.at) > self.length * 1e8) {
                out.push(s);
            }
        }
        out
    }
}

/// What a part does to the board.
fn part_result(p: &Heated, rise: &[f64], ambient: f64, within: impl Fn(&[(u32, f64)]) -> f64) -> PartResult {
    let rises = p.under.iter().map(|&(i, _)| rise[i as usize]);
    let hottest = rises.fold(f64::MIN, f64::max);
    let board: f64 = p.under.iter().map(|&(i, w)| w * rise[i as usize]).sum();
    PartResult {
        part: p.name.clone(),
        at: p.at,
        board: ambient + board,
        within: within(&p.under) * hottest,
        hottest: ambient + hottest,
        top: None,
        junction: None,
    }
}
