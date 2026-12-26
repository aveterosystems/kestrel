//! Turning solved values into answers.

use std::collections::HashSet;

use ecad_model::Point;
use rayon::prelude::*;

use super::doubt::Doubt;
use super::model::{CASE, Face, Heated, Inside, Model};
use super::parts::Lumps;
use super::place::{OnWay, Place};
use super::readings::Readings;
use super::shape::Shape;
use super::shares::spread_at;
use super::sinks::Mounted;
use super::solving::{Cooling, State};
use super::{COPPER, FINEST, Heat, HotPlace, PartResult, SinkHeat, SinkResult};
use crate::map::Map;
use crate::mesh::{CAUTION, Key, Sheet, Xy, worst_squares};
use crate::power::Lost;
use crate::setup::{Expected, Heatsink, Measured, PartHeat, Setup};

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
        let part = |(p, set): (&Heated, &PartHeat)| {
            let chip = |i: &Inside| Some(ambient + state.rise[i.value] + set.watts * i.to_chip?);
            let junction = p.inside.as_ref().and_then(chip);
            PartResult {
                top: self
                    .top_of(p, set, junction.map(|t| t - ambient), &state.rise, cooling)
                    .map(|t| ambient + t),
                junction,
                ..part_result(p, &state.rise, ambient)
            }
        };
        let parts: Vec<PartResult> = self.parts.iter().zip(&setup.parts).map(part).collect();
        let warming = setup.parts.iter().zip(&self.parts).filter(|(set, _)| set.watts > 0.0);
        let heated: Vec<Xy> = warming.map(|(_, p)| xy(p.at)).collect();
        let place = |values: &[(u32, f64)], at: Point| Place {
            shares: doubt.shares(&state.rise, values),
            on: OnWay::new(mean(&state.rise, values), xy(at), &heated),
        };
        // As sure as the board under it, in proportion, and further up the way of the heat.
        let body = |found: &PartResult, under: &Place| {
            let warm = found.junction.or(found.top).unwrap_or(found.board);
            Place {
                on: OnWay::new(warm - ambient, xy(found.at), &heated),
                ..under.clone()
            }
        };
        let expect = |of: &Measured| {
            let (celsius, values, at) = self.expected(shape, state, &parts, ambient, of)?;
            let mut place = place(&values, at);
            if let Measured::Chip(part) | Measured::Top(part) = of {
                place = body(parts.iter().find(|p| p.part == *part)?, &place);
            }
            let expected = Expected {
                ambient_c: ambient,
                celsius,
                shares: place.shares,
            };
            Some((expected, place.on))
        };
        let (readings, found) = Readings::new(&setup.readings, heat.error, expect);
        heat.readings = found;
        let judged = |(found, p): (PartResult, &Heated)| {
            let under = place(&p.under, p.at);
            let body = body(&found, &under);
            readings.part(found, &under, &body, ambient, heat.error)
        };
        let on_part = |of: &Heatsink| self.parts.iter().find(|p| p.name == of.part).map(|p| p.at);
        let sink = |(stands, of): (&Mounted, &Heatsink)| SinkResult {
            part: of.part.clone(),
            found: stands.as_ref().map_err(|why| *why).map(|s| {
                let place = place(&[(s.value as u32, 1.0)], on_part(of).unwrap_or(Point::ZERO));
                let judged = readings.judge(&place);
                SinkHeat {
                    celsius: ambient + state.rise[s.value] * judged.by,
                    within: judged.within.hypot(heat.error),
                    watts: cooling[s.face].watts(state.rise[s.value]),
                }
            }),
        };
        heat.sinks = self.sinks.iter().zip(&setup.heatsinks).map(sink).collect();
        heat.parts = parts.into_iter().zip(&self.parts).map(judged).collect();
        let foils = self.copper.iter().map(|s| (&*s.0, FINEST[0]));
        let meshes = foils.chain([(&*self.board.0, FINEST[1])]).zip(&errors);
        let meshes: Vec<_> = meshes.map(|((s, finest), e)| (s, &e[..], finest)).collect();
        let nodes = if readings.are_used() {
            let rise = readings.corrected(&state.rise, &sheets, &heated, doubt);
            sheets
                .par_iter()
                .map(|&s| s.0.spread_out(self.part_of(s, &rise)))
                .collect()
        } else {
            nodes
        };
        heat.maps = self.maps(shape, &nodes, ambient);
        heat.hottest = self.hottest(&heat.maps);
        for h in &mut heat.hottest {
            let layer = shape.stack.copper.iter().position(|c| c.id == h.layer).unwrap_or(0);
            let place = place(&self.around(layer, h.at), h.at);
            h.shares = place.shares;
            h.within = readings.judge(&place).within.hypot(heat.error) * (h.celsius - ambient);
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
        let shed = cooling[face].watts(rise[inside.value]) + self.passed_to_sink(inside.value, rise);
        let from_chip = chip.zip(set.junction_to_case).map(|(chip, ohms)| chip - ohms * shed);
        Some(from_chip.unwrap_or(rise[inside.value]))
    }

    /// What is worked out for a place that can be measured, if there is such a place: °C, the values behind it and where
    /// they lie.
    fn expected(
        &self,
        shape: &Shape,
        state: &State,
        parts: &[PartResult],
        ambient: f64,
        of: &Measured,
    ) -> Option<(f64, Lumps, Point)> {
        Some(match of {
            Measured::Chip(part) | Measured::Top(part) | Measured::Board(part) => {
                let i = parts.iter().position(|p| p.part == *part)?;
                let celsius = match of {
                    Measured::Chip(_) => parts[i].junction?,
                    Measured::Top(_) => parts[i].top?,
                    _ => parts[i].board,
                };
                (celsius, self.parts[i].under.clone(), parts[i].at)
            }
            Measured::Spot { layer, at } => {
                let layer = shape.stack.copper.iter().position(|c| c.name == *layer)?;
                let values = self.around(layer, *at);
                (!values.is_empty()).then_some((ambient + mean(&state.rise, &values), values, *at))?
            }
        })
    }

    /// The values around a place: those of the copper there, or of the laminate beside its layer.
    fn around(&self, layer: usize, at: Point) -> Vec<(u32, f64)> {
        let at = xy(at);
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
                    shares: [0.0; 6],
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

fn xy(at: Point) -> Xy {
    [at.x as f64, at.y as f64]
}

/// The mean of some values, each with its weight.
fn mean(rise: &[f64], values: &[(u32, f64)]) -> f64 {
    values.iter().map(|&(i, w)| w * rise[i as usize]).sum()
}

/// What a part does to the board, before anything is known of its range.
fn part_result(p: &Heated, rise: &[f64], ambient: f64) -> PartResult {
    let rises = p.under.iter().map(|&(i, _)| rise[i as usize]);
    let hottest = rises.fold(f64::MIN, f64::max);
    PartResult {
        part: p.name.clone(),
        at: p.at,
        board: ambient + mean(rise, &p.under),
        within: 0.0,
        body_within: 0.0,
        hottest: ambient + hottest,
        top: None,
        junction: None,
    }
}
