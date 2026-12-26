//! The air a board has warmed. It lies over the rest of the board before it gets away, and takes less heat there.
//!
//! The film of still air (`air`) tells what goes from the board to the air right above it. How warm that air is
//! follows from where the board is warm: over a level board it spreads sideways, and along an upright one it rises.
//! When the air also moves, `wind` tells what it does.
//! Both ways are kept to the simplest law that holds for the boards of which the air was solved together with the
//! board, by `tests/air_and_board.py` and `tests/air_upright.py`.

use ecad_model::Rect;

use super::air::{Near, blend, mean, moving, still, together};
use super::bumps::{Bump, stirred};
use super::model::{BOTTOM, TOP};
use super::patch::Patch;
use super::shares::spread;
use super::wind::Wind;
use crate::Failure;
use crate::control::Control;
use crate::copper::Outlines;
use crate::equations::{self, Csr, Multigrid};
use crate::mesh::{Sheet, Xy};
use crate::setup::{Air, Standing, WindFrom};

/// Over a level board: what the air loses to the room, against what it takes from the board for each kelvin, and how
/// far it carries heat sideways, against the size of the warm patch.
const LEVEL: [f64; 2] = [0.711, 2.39];
/// Along an upright board, over a climb as high as the warm patch: the share by which the air nears the board's
/// temperature, and the share by which it nears the room's.
const RISING: [f64; 2] = [0.955, 0.30];

/// Cells of air, in nanometres, and how many there are at most along the board.
const CELL: f64 = 1e6;
const MOST: f64 = 256.0;

/// What cools a board at one moment.
pub(super) struct Over {
    /// Each cell of the top and of the bottom.
    faces: [Vec<Near>; 2],
    /// W/m²K from the edges to the room.
    pub edge: f64,
}

/// Even cells over the whole board.
#[derive(Default)]
pub(super) struct WarmAir {
    /// Metres along one cell.
    side: f64,
    /// How many cells lie side by side.
    wide: usize,
    /// The cell over each value of the copper and the laminate.
    cell_of: Vec<u32>,
    /// What a cell sees of a plane of laminate: the cell, the value, and its share of the cell.
    under: Vec<(u32, u32, f64)>,
    /// Where the values of the topmost and of the lowest plane start.
    planes: [usize; 2],
    /// Whether there is board under a cell.
    board: Vec<bool>,
    /// The parts that stand on the top and the bottom.
    bumps: [Vec<Bump>; 2],
}

impl WarmAir {
    /// `sheets` are all the layers of copper and planes of laminate, in the order of their values.
    pub(super) fn new<'a>(
        sheets: impl Iterator<Item = &'a Sheet>,
        laminate: &Sheet,
        outline: &Outlines,
        planes: [usize; 2],
        bumps: [Vec<Bump>; 2],
    ) -> Self {
        let bounds = Rect::around(outline.iter().flatten().copied());
        let min = [bounds.min.x, bounds.min.y].map(|v| v as f64);
        let long = [bounds.max.x - bounds.min.x, bounds.max.y - bounds.min.y].map(|v| v.max(1) as f64);
        let side = CELL.max(long[0].max(long[1]) / MOST);
        let [wide, high] = long.map(|v| (v / side).ceil() as usize);
        let cell = |p: Xy| {
            let [x, y] = [0, 1].map(|k| ((p[k] - min[k]).max(0.0) / side) as usize);
            (y.min(high - 1) * wide + x.min(wide - 1)) as u32
        };
        let cell_of = sheets.flat_map(Sheet::places).map(cell).collect();
        let mut under = Vec::new();
        for c in &laminate.cells {
            let square = laminate.square(c);
            let steps = (square.side / side).ceil().max(1.0) as usize;
            let share = c.moments[0] * (square.side / side / steps as f64).powi(2);
            for step in 0..steps * steps {
                let local = [step % steps, step / steps].map(|v| (v as f64 + 0.5) / steps as f64);
                let at = cell([0, 1].map(|k| square.min[k] + local[k] * square.side));
                let near = spread(laminate, c.nodes, local).into_iter();
                under.extend(near.map(|(i, w)| (at, i, w * share)));
            }
        }
        let mut covered = vec![0.0; wide * high];
        under.iter().for_each(|u| covered[u.0 as usize] += u.2);
        under.iter_mut().for_each(|u| u.2 /= covered[u.0 as usize]);
        Self {
            side: side * 1e-9,
            wide,
            cell_of,
            under,
            planes,
            board: covered.iter().map(|&c| c > 0.0).collect(),
            bumps,
        }
    }

    /// What cools each cell of the top and of the bottom, and the W/m²K on the edges. `length` runs along the board in
    /// metres.
    pub(super) fn over(
        &self,
        air: &Air,
        patches: [Patch; 2],
        length: f64,
        rise: &[f64],
        control: &Control,
    ) -> Result<Over, Failure> {
        if let Some(films) = air.film {
            let even = |film| vec![Near { film, kelvin: 0.0 }; self.board.len()];
            return Ok(Over {
                faces: films.map(even),
                edge: (films[0] + films[1]) / 2.0,
            });
        }
        let one = |way: usize| {
            let warm = self.warmth(way, rise);
            let patch = patches[way];
            let kelvin = match air.board {
                Standing::Upright => self.rising(warm.clone(), patch.height),
                Standing::Flat => self.level(&warm, patch.size, control)?,
            };
            let film = still(air, patch);
            let mut near: Vec<Near> = kelvin.into_iter().map(|kelvin| Near { film, kelvin }).collect();
            let mut strength = self.strength(&near, &warm);
            if air.speed > 0.0 {
                let wind = self.moving(air, patch, length, way, &warm);
                let both = [strength, self.strength(&wind, &warm)];
                near.iter_mut()
                    .zip(wind)
                    .for_each(|(n, w)| *n = together([*n, w], both));
                strength = blend(both[0], both[1]);
            }
            Ok::<_, Failure>((near, strength))
        };
        let ((top, edge), (bottom, _)) = (one(TOP)?, one(BOTTOM)?);
        Ok(Over {
            faces: [top, bottom],
            edge,
        })
    }

    /// The kelvin of every cell of a face.
    fn warmth(&self, way: usize, rise: &[f64]) -> Vec<f64> {
        let mut warm = vec![0.0; self.board.len()];
        let values = &rise[self.planes[way]..];
        for &(cell, i, share) in &self.under {
            warm[cell as usize] += share * values[i as usize];
        }
        warm
    }

    /// W/m²K from a face to the room, on average over the heat it gives off.
    fn strength(&self, near: &[Near], warm: &[f64]) -> f64 {
        let (mut lost, mut all) = (0.0, 0.0);
        for ((n, t), _) in near.iter().zip(warm).zip(&self.board).filter(|(_, board)| **board) {
            lost += n.film * (t - n.kelvin) * t;
            all += t * t;
        }
        if all > 0.0 { (lost / all).max(0.0) } else { near[0].film }
    }

    /// What moving air alone does to each cell.
    fn moving(&self, air: &Air, patch: Patch, length: f64, way: usize, warm: &[f64]) -> Vec<Near> {
        let Some(from) = air.wind_from else {
            let film = moving(air, patch, length);
            return vec![Near { film, kelvin: 0.0 }; warm.len()];
        };
        let (wide, high) = (self.wide, warm.len() / self.wide);
        let mut near = vec![Near::default(); warm.len()];
        let wind = Wind::new(air, patch, self.side, wide.max(high));
        let (lines, long) = match from {
            WindFrom::Left | WindFrom::Right => (high, wide),
            WindFrom::Top | WindFrom::Bottom => (wide, high),
        };
        let metres = |cells: usize| cells as f64 * self.side;
        let stirred = stirred(
            &self.bumps[way],
            from,
            [metres(wide), metres(high)],
            air.speed,
            mean(air, patch.rise).viscosity,
            (0..lines).map(|line| (line as f64 + 0.5) * self.side),
        );
        for (line, stirred) in stirred.into_iter().enumerate() {
            let cell = |i: usize| match from {
                WindFrom::Left => line * wide + i,
                WindFrom::Right => line * wide + wide - 1 - i,
                WindFrom::Top => i * wide + line,
                WindFrom::Bottom => (high - 1 - i) * wide + line,
            };
            let cells: Vec<usize> = (0..long).map(cell).skip_while(|&c| !self.board[c]).collect();
            // Over a gap the air keeps what it has, much as over board that is as warm as before.
            let mut last = 0.0;
            let warm = cells.iter().map(|&c| {
                last = if self.board[c] { warm[c] } else { last };
                last
            });
            let stirred = (stirred / self.side) as usize;
            let along = wind.along(&warm.collect::<Vec<f64>>(), stirred.saturating_sub(long - cells.len()));
            cells.into_iter().zip(along).for_each(|(c, n)| near[c] = n);
        }
        near
    }

    /// What cools a value on one side.
    pub(super) fn at(&self, over: &Over, way: usize, value: u32) -> Near {
        over.faces[way][self.cell_of[value as usize] as usize]
    }

    /// Air that climbs along an upright board, from the lower edge of the drawing to the upper one.
    fn rising(&self, mut warm: Vec<f64>, height: f64) -> Vec<f64> {
        let step = self.side / height;
        let [near, away] = RISING.map(|v| v * step);
        let mut below = vec![0.0; self.wide];
        for (row, board) in warm.chunks_mut(self.wide).zip(self.board.chunks(self.wide)).rev() {
            for ((t, below), board) in row.iter_mut().zip(&mut below).zip(board) {
                let near = if *board { near } else { 0.0 };
                *below = (*below + near * *t) / (1.0 + near + away);
                *t = *below;
            }
        }
        warm
    }

    /// Air that spreads over a level board, in balance with it and with the room. Past the edge it goes on alike,
    /// which takes as much heat over the edge as a layer without end would.
    fn level(&self, warm: &[f64], size: f64, control: &Control) -> Result<Vec<f64>, Failure> {
        let [lost, reach] = LEVEL;
        let sideways = reach * size / self.side;
        let mut entries = Vec::with_capacity(warm.len() * 5);
        for (i, &board) in self.board.iter().enumerate() {
            entries.push((i as u32, i as u32, if board { 1.0 + lost } else { 1.0 }));
            let beside = [
                (i % self.wide > 0).then(|| i - 1),
                (i % self.wide + 1 < self.wide).then_some(i + 1),
                i.checked_sub(self.wide),
                (i + self.wide < warm.len()).then_some(i + self.wide),
            ];
            for next in beside.into_iter().filter(|_| board) {
                match next.filter(|&n| self.board[n]) {
                    Some(n) => entries.extend([
                        (i as u32, i as u32, sideways * sideways),
                        (i as u32, n as u32, -sideways * sideways),
                    ]),
                    None => entries.push((i as u32, i as u32, sideways * lost.sqrt())),
                }
            }
        }
        let matrix = Csr::from_entries(warm.len(), &entries);
        let grid = Multigrid::new(&matrix, control)?;
        let mut air = warm.to_vec();
        equations::solve(&matrix, &grid, warm, &mut air, GOAL, 0.0, control)?;
        Ok(air)
    }
}

/// How exactly the warmth of level air is solved for.
const GOAL: f64 = 1e-7;

#[cfg(test)]
mod tests {
    use ecad_model::{PadShape, Point};

    use super::*;
    use crate::heat::{GOAL as LAST, Model, Shape};
    use crate::setup::{PartHeat, Setup};
    use crate::small_boards::*;

    /// W/m²K that air takes off a board that is 30 K warm all over.
    fn film(standing: Standing, wide: f64, high: f64, ambient: f64) -> f64 {
        let mut b = board(1, 35.0, 1.6);
        edge(&mut b, slab(0.0, 0.0, wide, high));
        copper(&mut b, A, F, vec![slab(0.0, 0.0, wide, high)]);
        let mut setup = Setup::default();
        setup.air.board = standing;
        setup.air.ambient_c = ambient;
        setup.air.emissivity = 0.0;
        let control = Control::default();
        let shape = Shape::new(&b, &setup, &control).unwrap();
        let model = Model::new(&b, &setup, &shape, &[], 1.0, &control).unwrap();
        let rise = vec![30.0; model.size];
        let over = model.warm_air(&setup, &rise, &control).unwrap();
        let cooling = model.cooling(&setup, &rise, &over);
        let top = model.faces.iter().zip(&cooling).filter(|(f, _)| f.way == TOP);
        top.map(|(_, c)| c.watts(30.0)).sum::<f64>() / (30.0 * model.face_m2)
    }

    /// Incropera and DeWitt, example 9.3: the sides of a long duct 0.3 m high at 45 °C, in air at 15 °C. Nothing here
    /// was fitted to it.
    #[test]
    fn an_even_board_cools_like_the_side_of_the_textbook_duct() {
        let got = film(Standing::Upright, 200.0, 300.0, 15.0);
        assert!((got / 4.23 - 1.0).abs() < 0.04, "{got}");
    }

    /// The rise under a part of 2 W in the middle of a dull board of 120 × 120 mm, and the watts it loses.
    fn dull(set: impl Fn(&mut Air)) -> (f64, f64) {
        let mut b = board(1, 35.0, 1.6);
        edge(&mut b, slab(0.0, 0.0, 120.0, 120.0));
        copper(&mut b, A, F, vec![slab(0.0, 0.0, 120.0, 120.0)]);
        let pad = smd("1", Point::mm(60.0, 60.0), PadShape::Rect, 5.0, 5.0, A, F);
        add(&mut b, part("X", Point::ZERO, vec![pad]));
        let mut setup = Setup::default();
        setup.air.emissivity = 0.0;
        set(&mut setup.air);
        setup.parts = vec![PartHeat {
            part: "X".into(),
            watts: 2.0,
            ..Default::default()
        }];
        let control = Control::default();
        let shape = Shape::new(&b, &setup, &control).unwrap();
        let model = Model::new(&b, &setup, &shape, &[], 1.0, &control).unwrap();
        let mut state = model.start(None);
        let cooling = model.solve(&setup, &[], &mut state, LAST, &control).unwrap();
        let faces = model.faces.iter().zip(&cooling);
        let lost = faces.map(|(f, c)| c.watts(state.rise[f.value as usize])).sum();
        let under = model.parts[0].under.iter();
        (under.map(|&(i, w)| w * state.rise[i as usize]).sum(), lost)
    }

    /// A dull board has nothing but the air, so how warm that is and how warm the board is hang on each other most.
    #[test]
    fn a_dull_board_still_settles() {
        for standing in [Standing::Upright, Standing::Flat] {
            let (_, lost) = dull(|air| air.board = standing);
            assert!((lost / 2.0 - 1.0).abs() < 1e-4, "{lost} W");
        }
    }

    #[test]
    fn the_wind_does_the_same_from_every_side() {
        let from = [WindFrom::Left, WindFrom::Right, WindFrom::Top, WindFrom::Bottom];
        let all = from.map(|from| {
            let (rise, lost) = dull(|air| (air.speed, air.wind_from) = (3.0, Some(from)));
            assert!((lost / 2.0 - 1.0).abs() < 1e-4, "{lost} W");
            rise
        });
        assert!(all.iter().all(|r| (r / all[0] - 1.0).abs() < 0.01), "{all:?}");
    }
}
