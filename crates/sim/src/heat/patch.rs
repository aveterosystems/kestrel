//! How large and how warm the hot part of a face is, as the air sees it.
//!
//! The formulas for still air are for plates of one temperature, whose size is their area over the length
//! around them. A board is seldom such a plate: a hot track warms a strip a few millimetres wide, and air rises
//! from that strip much as it would from a plate that small.

use rayon::prelude::*;

use super::model::{Model, TOP};
use crate::mesh::{Cell, slope};

/// The plate of one temperature that stands in for a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Patch {
    /// Kelvin above the air, on average over the heat it gives off.
    pub rise: f64,
    /// Its area over the length around it, in metres.
    pub size: f64,
    /// Its height in metres when the board stands as it is drawn, on average over its width.
    pub height: f64,
    /// How much of the length around it is the board's own rim, from 0 to 1.
    pub rim: f64,
    /// Its size against that of the whole face.
    pub share: f64,
}

impl Model {
    /// The patch on a face, for a given temperature rise of everything.
    ///
    /// Cut at every temperature in turn, the parts of a face warmer than that have an area and a length around
    /// them. Summed over all temperatures, the areas come to the integral of the rise, and the lengths to that of
    /// its slope, plus the rise along the board's own edges (the coarea formula). A plate of one temperature gives
    /// its own size exactly.
    pub(super) fn patch(&self, way: usize, rise: &[f64]) -> Patch {
        let (mut sum, mut squares) = (0.0, 0.0);
        for f in self.faces.iter().filter(|f| f.way == way) {
            let t = rise[f.value as usize];
            sum += f.m2 * t;
            squares += f.m2 * t * t;
        }
        let whole = self.whole();
        if sum <= 0.0 || self.planes.all.is_empty() {
            return whole;
        }
        let outlines = self.outlines(way, rise);
        let size = outlines.size().min(whole.size);
        Patch {
            rise: squares / sum,
            size,
            share: size / whole.size,
            height: outlines.height().min(whole.height),
            rim: outlines.rim(),
        }
    }

    /// A whole face, as warm as the air.
    fn whole(&self) -> Patch {
        let [around, across] = [0, 1].map(|i| self.rim[i].iter().map(|r| r.1).sum());
        let all = Outlines([self.face_m2, around, across, around]);
        Patch {
            rise: 0.0,
            size: all.size(),
            height: all.height(),
            rim: 1.0,
            share: 1.0,
        }
    }

    /// Sums over the plane of laminate nearest to a face.
    fn outlines(&self, way: usize, rise: &[f64]) -> Outlines {
        let (sheet, first) = &self.board;
        let plane = if way == TOP { 0 } else { self.planes.all.len() - 1 };
        let from = first + plane * sheet.free;
        let values = &rise[from..from + sheet.free];
        let nodes = sheet.spread_out(values);
        let inside = sheet.cells.par_iter().map(|c: &Cell| {
            let v = c.nodes.map(|n| nodes[n as usize]);
            let side = sheet.square(c).side * 1e-9;
            let [x, y] = slope(v, [0.5; 2]);
            let share = c.moments[0] * side;
            [side * v.iter().sum::<f64>() / 4.0, x.hypot(y), y.abs()].map(|v| share * v)
        });
        // Added up in their order, so that the same board gives the same answer every time.
        let inside: Vec<_> = inside.collect();
        let [area, around, across] = [0, 1, 2].map(|i| inside.iter().map(|v| v[i]).sum::<f64>());
        let edge = |i: usize| self.rim[i].iter().map(|&(i, m)| m * values[i as usize]).sum::<f64>();
        Outlines([area, around + edge(0), across + edge(1), edge(0)])
    }
}

/// Over all temperatures: the area of what is warmer, the length around it, how much of that length runs across the
/// board as it is drawn, and how much of it is the board's rim.
struct Outlines([f64; 4]);

impl Outlines {
    fn size(&self) -> f64 {
        self.0[0] / self.0[1]
    }

    /// Across its width every shape is bounded twice, once above and once below.
    fn height(&self) -> f64 {
        2.0 * self.0[0] / self.0[2]
    }

    fn rim(&self) -> f64 {
        self.0[3] / self.0[1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::Control;
    use crate::heat::Shape;
    use crate::setup::Setup;
    use crate::small_boards::*;

    /// The size and height in millimetres and the share of rim, for the patch on a face 40 mm wide and 20 mm high.
    fn patch(rise: impl Fn(f64, f64) -> f64) -> [f64; 3] {
        let mut b = board(1, 35.0, 1.6);
        edge(&mut b, slab(0.0, 0.0, 40.0, 20.0));
        copper(&mut b, A, F, vec![slab(10.0, 10.0, 11.0, 11.0)]);
        let (setup, control) = (Setup::default(), Control::default());
        let shape = Shape::new(&b, &setup, &control).unwrap();
        let model = Model::new(&b, &setup, &shape, &[], 1.0, &control).unwrap();
        let (sheet, first) = &model.board;
        let mut values = vec![1.0; model.size];
        for c in &sheet.cells {
            for (i, &n) in c.nodes.iter().enumerate() {
                if let [(free, _)] = sheet.ties(n) {
                    let [x, y] = sheet.square(c).corner(i).map(|v| v * 1e-6);
                    values[first + *free as usize] = rise(x, y);
                }
            }
        }
        let outlines = model.outlines(TOP, &values);
        [outlines.size() * 1e3, outlines.height() * 1e3, outlines.rim()]
    }

    #[test]
    fn a_patch_has_the_size_of_what_is_warm() {
        let close = |got: [f64; 3], want: [f64; 3]| {
            let off = |i: usize| (got[i] / want[i] - 1.0).abs();
            assert!((0..3).all(|i| off(i) < 0.01), "{got:?}, not {want:?}");
        };
        close(patch(|_, _| 3.0), [800.0 / 120.0, 20.0, 1.0]);
        // Warmer to the right: every warm part is as high as the board, and on average half as wide.
        // The slope adds as much outline as the whole face, 800, to the 2400 along the rim.
        close(patch(|x, _| x), [16_000.0 / 3200.0, 20.0, 0.75]);
        // Warmer upwards: as wide as the board, and on average half as high.
        close(patch(|_, y| y), [8000.0 / 2000.0, 10.0, 0.6]);
    }
}
