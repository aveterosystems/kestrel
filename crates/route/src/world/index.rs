//! Finds what is near a leg.

use ecad_model::{LayerSet, Nm, Point, Rect};
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, Envelope, RTree, RTreeObject, SelectionFunction};

use super::Thing;

type Spot = GeomWithData<Rectangle<[f64; 2]>, u32>;
type Bounds = AABB<[f64; 2]>;

/// One tree for each copper layer, as a leg is on one of them, and one for vias, which go through many.
pub(super) struct Index {
    whole: RTree<Spot>,
    layers: Vec<(LayerSet, RTree<Spot>)>,
}

impl Index {
    pub fn new(things: &[Thing], copper: LayerSet) -> Self {
        let tree = |layers: LayerSet| {
            let near = things.iter().enumerate().filter(|(_, t)| t.layers.0 & layers.0 != 0);
            RTree::bulk_load(
                near.map(|(n, t)| GeomWithData::new(corners(t.bounds), n as u32))
                    .collect(),
            )
        };
        let alone = copper.iter().map(|layer| std::iter::once(layer).collect());
        Self {
            whole: tree(copper),
            layers: alone.map(|layer| (layer, tree(layer))).collect(),
        }
    }

    /// Everything on some of `layers`, and perhaps more, with a box within `reach` of the leg.
    pub fn near(&self, a: Point, b: Point, reach: Nm, layers: LayerSet) -> impl Iterator<Item = u32> + '_ {
        let alone = self.layers.iter().find(|(layer, _)| layer.0 == layers.0);
        let tree = alone.map_or(&self.whole, |(_, tree)| tree);
        let found = tree.locate_with_selection_function(Leg::new(a, b, reach));
        found.map(|spot| spot.data)
    }
}

fn corners(Rect { min, max }: Rect) -> Rectangle<[f64; 2]> {
    Rectangle::from_corners([min.x as f64, min.y as f64], [max.x as f64, max.y as f64])
}

/// Boxes that a leg with a square brush meets. A box round a slanted leg would hold far more.
pub(crate) struct Leg {
    /// The box round the leg, with the reach on all sides.
    bounds: Bounds,
    middle: [f64; 2],
    /// Square to the leg.
    side: [f64; 2],
    reach: f64,
}

impl Leg {
    pub fn new(a: Point, b: Point, reach: Nm) -> Self {
        let Rect { min, max } = Rect::around([a, b]).grown(reach);
        let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
        let length = dx.hypot(dy).max(1.0);
        Self {
            bounds: AABB::from_corners([min.x as f64, min.y as f64], [max.x as f64, max.y as f64]),
            middle: [(a.x + b.x) as f64 / 2.0, (a.y + b.y) as f64 / 2.0],
            side: [-dy / length, dx / length],
            reach: reach as f64,
        }
    }

    fn meets(&self, other: &Bounds) -> bool {
        if !self.bounds.intersects(other) {
            return false;
        }
        let ([x0, y0], [x1, y1]) = (other.lower(), other.upper());
        let [sx, sy] = self.side;
        let apart = ((x0 + x1) / 2.0 - self.middle[0]) * sx + ((y0 + y1) / 2.0 - self.middle[1]) * sy;
        let half = (x1 - x0) / 2.0 * sx.abs() + (y1 - y0) / 2.0 * sy.abs();
        apart.abs() <= half + self.reach + 1.0
    }
}

impl Leg {
    /// Whether a box is so far away that nothing in it can be within `need` of the leg, which is at most the
    /// reach.
    pub fn is_far(&self, other: Rect, need: f64) -> bool {
        let spare = self.reach - need;
        let ([x0, y0], [x1, y1]) = (self.bounds.lower(), self.bounds.upper());
        let beside =
            |least: Nm, most: Nm, low: f64, high: f64| least as f64 > high - spare || (most as f64) < low + spare;
        if beside(other.min.x, other.max.x, x0, x1) || beside(other.min.y, other.max.y, y0, y1) {
            return true;
        }
        let nearer = Leg { reach: need, ..*self };
        !nearer.meets(&corners(other).envelope())
    }
}

impl SelectionFunction<Spot> for Leg {
    fn should_unpack_parent(&self, envelope: &Bounds) -> bool {
        self.meets(envelope)
    }

    fn should_unpack_leaf(&self, leaf: &Spot) -> bool {
        self.meets(&leaf.envelope())
    }
}
