//! Whether a model fits its footprint: its leads land on their pads, and it stays inside the courtyard.
//! Both are measured on the triangles that were built, so they hold for whatever the sizes are.

use super::{
    Fit, Generic,
    solid::{Solid, colour},
};

/// How far a model may stray past its courtyard, in millimetres, for rounding in the files.
const SLACK: f64 = 0.05;

/// Measures how a model built from `solid` fits. `courtyard` is the box of the footprint's, as a model sees it.
pub(super) fn fit(generic: &Generic, solid: &Solid, courtyard: Option<[[f64; 2]; 2]>) -> Fit {
    let feet = feet(solid);
    let on = |t: &&super::Terminal| {
        let inside = |p: &[f64; 2]| (0..2).all(|i| (p[i] - t.at[i]).abs() <= t.half[i] + 0.01);
        feet.iter().any(inside)
    };
    Fit {
        on_pads: generic.leads().filter(on).count(),
        leads: generic.leads().count(),
        inside_courtyard: courtyard.map(|[low, high]| {
            let [min, max] = generic.reach(solid);
            (0..2).all(|i| min[i] >= low[i] - SLACK && max[i] <= high[i] + SLACK)
        }),
    }
}

impl Generic {
    /// The box of the model seen from above, `[min, max]`, as a model sees the footprint.
    pub(super) fn reach(&self, solid: &Solid) -> [[f64; 2]; 2] {
        let mut min = [f64::MAX; 2];
        let mut max = [f64::MIN; 2];
        for (_, triangle) in solid.triangles() {
            for [x, y, _] in triangle.map(|p| p.map(f64::from)) {
                let p = if self.turned { [-y, x] } else { [x, y] };
                let p = [p[0] + self.centre[0], p[1] + self.centre[1]];
                min = [min[0].min(p[0]), min[1].min(p[1])];
                max = [max[0].max(p[0]), max[1].max(p[1])];
            }
        }
        [min, max]
    }
}

/// The middles of the metal faces that stand on the board or go through it.
fn feet(solid: &Solid) -> Vec<[f64; 2]> {
    let metal = [colour::TIN, colour::GOLD];
    let low = |t: &[[f32; 3]; 3]| t.iter().all(|p| p[2] <= 0.02);
    let middle = |t: [[f32; 3]; 3]| [0, 1].map(|i| t.iter().map(|p| f64::from(p[i])).sum::<f64>() / 3.0);
    solid
        .triangles()
        .filter(|(c, t)| metal.contains(c) && low(t))
        .map(|(_, t)| middle(t))
        .collect()
}
