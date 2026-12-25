//! Squares of one layer, so that all copper can be looked at together, on all cores and again only
//! where something changed.

use std::collections::HashSet;

use ecad_model::{LayerId, Nm, Point, Rect};

use super::{Entry, Scene};

const SIZE: Nm = 10_000_000;

/// How far beyond a tile its copper is looked at. What is wrong within a tile must show within this.
const MARGIN: Nm = 2_000_000;

/// KiCad cannot hold anything larger.
const LARGEST: Nm = 1 << 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(in crate::drc) struct Tile {
    pub layer: LayerId,
    x: i32,
    y: i32,
}

impl Tile {
    /// All tiles with copper on them.
    pub fn all(scene: &Scene) -> HashSet<Self> {
        let mut tiles = HashSet::new();
        for layer in scene.copper().iter() {
            for entry in scene.layer(layer).iter().chain(scene.fills(layer).iter()) {
                tiles.extend(Self::under(layer, &entry.outline.bounds));
            }
        }
        tiles
    }

    /// None for things without a size, or larger than a board can be, which only damaged files have.
    fn under(layer: LayerId, bounds: &Rect) -> impl Iterator<Item = Self> + use<> {
        let across = |min: Nm, max: Nm| {
            let is_sound = max.checked_sub(min).is_some_and(|size| size <= LARGEST);
            let last = if is_sound { max.div_euclid(SIZE) + 1 } else { Nm::MIN };
            min.div_euclid(SIZE)..last
        };
        let columns = across(bounds.min.x, bounds.max.x);
        let rows = across(bounds.min.y, bounds.max.y);
        columns.flat_map(move |x| {
            rows.clone().map(move |y| Self {
                layer,
                x: x as i32,
                y: y as i32,
            })
        })
    }

    /// The tiles that look at anything in a box.
    pub fn seeing(layer: LayerId, place: &Rect) -> impl Iterator<Item = Self> + use<> {
        Self::under(layer, &place.grown(MARGIN))
    }

    /// Whether a place is its own. Each place belongs to one tile.
    pub fn owns(&self, p: Point) -> bool {
        (p.x.div_euclid(SIZE), p.y.div_euclid(SIZE)) == (self.x as Nm, self.y as Nm)
    }

    /// The tile and what is looked at around it.
    pub fn window(&self) -> Rect {
        let min = Point::new(self.x as Nm * SIZE, self.y as Nm * SIZE);
        Rect::around([min, min + Point::new(SIZE, SIZE)]).grown(MARGIN)
    }

    /// Everything in the window, zones last.
    pub fn entries<'s>(&self, scene: &'s Scene) -> impl Iterator<Item = &'s Entry> + use<'s> {
        let window = self.window();
        let items = scene.layer(self.layer).near(&window, 0);
        items.chain(scene.fills(self.layer).near(&window, 0))
    }
}
