//! Places that the project's own rules look into, where they can ask for something else.

use ecad_model::{Point, Rect};
use ecad_rules::{Item, Rules};

use super::box_of;

/// Outside these boxes, what is asked of a track does not depend on where it is.
pub(crate) struct Watched(Vec<Rect>);

impl Watched {
    pub fn new(rules: &Rules) -> Self {
        if rules.source().is_empty() {
            return Self(Vec::new());
        }
        let board = rules.board();
        let of_footprints = board.footprints.iter().flat_map(|f| f.zones.iter());
        let zones = board.zones.iter().chain(of_footprints);
        let zones = zones.filter(|z| rules.look_into(Item::Zone(z, None)));
        let zones = zones.map(|z| Rect::around(z.outline.iter().flatten().copied()));
        let footprints = board.footprints.iter().filter(|f| rules.look_into(Item::Footprint(f)));
        let courtyards = footprints.map(|f| {
            let courtyards = rules.courtyards(f);
            let sides = [&courtyards.top, &courtyards.bottom].into_iter().flatten();
            sides.fold(Rect::EMPTY, |all, side| all.union(side.bounds))
        });
        Self(zones.chain(courtyards).filter(|r| !r.is_empty()).collect())
    }

    /// Whether a track along this leg can be in one of them. `reach` is half its width.
    pub fn has(&self, a: Point, b: Point, reach: i64) -> bool {
        let bounds = box_of(a, b).grown(reach);
        self.0.iter().any(|r| r.intersects(&bounds))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn boxes(&self) -> &[Rect] {
        &self.0
    }

    /// The boxes that a leg meets.
    pub fn near(&self, a: Point, b: Point, reach: i64) -> impl Iterator<Item = &Rect> {
        let bounds = box_of(a, b).grown(reach);
        self.0.iter().filter(move |r| r.intersects(&bounds))
    }
}
