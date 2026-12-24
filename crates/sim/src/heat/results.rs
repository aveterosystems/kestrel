//! Turning solved values into answers.

use std::collections::HashSet;

use ecad_model::Point;
use rayon::prelude::*;

use super::model::{Heated, Model};
use super::shape::Shape;
use super::solving::State;
use super::{COPPER, FINEST, Heat, HotPlace, PartResult};
use crate::map::Map;
use crate::mesh::{CAUTION, Key, Sheet, worst_squares};
use crate::power::Lost;
use crate::setup::Setup;

impl Model {
    /// Turns the solved values into answers, with the squares to split for better ones: by copper
    /// layer, and last the laminate.
    pub(crate) fn results(
        &self,
        setup: &Setup,
        shape: &Shape,
        copper: &[Lost],
        cooling: &[f64],
        state: &State,
    ) -> (Heat, Vec<HashSet<Key>>) {
        let ambient = setup.air.ambient_c;
        let mut heat = Heat {
            from_parts: setup.parts.iter().map(|p| p.watts).sum(),
            from_copper: copper.iter().map(|c| c.2).sum(),
            ..Default::default()
        };
        for (f, g) in self.faces.iter().zip(cooling) {
            heat.out[f.way] += g * state.rise[f.value as usize];
        }
        let given = heat.from_parts + heat.from_copper;
        if given > 0.0 {
            heat.imbalance = (heat.out.iter().sum::<f64>() - given).abs() / given;
        }
        heat.parts = self
            .parts
            .iter()
            .map(|p| part_result(p, &state.rise, ambient))
            .collect();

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
        let foils = self.copper.iter().map(|s| (&*s.0, FINEST[0]));
        let meshes = foils.chain([(&*self.board.0, FINEST[1])]).zip(&errors);
        let meshes: Vec<_> = meshes.map(|((s, finest), e)| (s, &e[..], finest)).collect();
        heat.maps = self.maps(shape, &nodes, ambient);
        heat.hottest = self.hottest(&heat.maps);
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

fn part_result(p: &Heated, rise: &[f64], ambient: f64) -> PartResult {
    let rises = p.under.iter().map(|&(i, _)| rise[i as usize]);
    PartResult {
        part: p.name.clone(),
        at: p.at,
        board: ambient + p.under.iter().map(|&(i, w)| w * rise[i as usize]).sum::<f64>(),
        hottest: ambient + rises.fold(f64::MIN, f64::max),
        junction: p.junction.map(|j| ambient + rise[j]),
    }
}
