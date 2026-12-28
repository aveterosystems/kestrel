//! What a text on the silkscreen would run into at a place where it is not yet, for whoever looks for a place for it.
//! It asks what the checks ask, so a text put where nothing is in the way has no findings there.

use std::sync::LazyLock;

use ecad_connect::Connectivity;
use ecad_model::{Footprint, LayerId, Nm, Text};
use ecad_rules::shape::Outline;
use ecad_rules::{Constraint, Item, ItemId, Rules};

use super::checks::{clashes, silk_edge};
use super::scene::{Scene, ZoneOutlines};

/// Silkscreen has no nets.
static UNCONNECTED: LazyLock<Connectivity> = LazyLock::new(Connectivity::default);

/// A board as texts on its silkscreen find it.
pub struct Silkscreen<'a> {
    scene: Scene<'a>,
}

impl<'a> Silkscreen<'a> {
    pub fn new(rules: &'a Rules) -> Self {
        Self {
            scene: Scene::new(rules, &UNCONNECTED, &ZoneOutlines::new()),
        }
    }

    /// How far apart two things on the silkscreen are at most asked to be.
    pub fn reach(&self) -> Nm {
        self.scene.rules.largest(Constraint::SilkClearance)
    }

    /// Whether some of it is on the board. Everything is when the board has no edge.
    pub fn is_on_board(&self, outline: &Outline) -> bool {
        self.scene.boundary.has(outline)
    }

    /// Whether the edge of the board, or of a slot in it, is nearer than this.
    pub fn is_near_edge(&self, outline: &Outline, reach: Nm) -> bool {
        let mut edges = self.scene.boundary.edges.near(&outline.bounds, reach);
        edges.any(|edge| outline.nearest(&edge.outline, reach as f64).is_some())
    }

    /// How many findings there would be about a text, whose outline this is: on the openings of the solder mask, holes,
    /// other silkscreen and the edge of the board, or where a rule forbids it. What is `left_out` doesn't count.
    pub fn findings(
        &self,
        id: ItemId,
        (text, part): (&Text, Option<&Footprint>),
        outline: &Outline,
        left_out: &dyn Fn(ItemId) -> bool,
    ) -> usize {
        let item = Item::Text(text, part);
        let near = match self.is_on_board(outline) {
            true => clashes(&self.scene, (id, item), (text.layer, outline), left_out).len(),
            false => 0,
        };
        let on_edge = silk_edge(&self.scene, id, item, outline).is_some();
        let is_forbidden = self.scene.rules.forbidden(item).is_some();
        near + usize::from(on_edge) + usize::from(is_forbidden)
    }

    /// Whether two things on one layer of silkscreen are too near to each other. What lies beside the board doesn't
    /// count.
    pub fn is_too_near(&self, layer: LayerId, (a, one): (Item, &Outline), (b, other): (Item, &Outline)) -> bool {
        let asked = self.scene.rules.ask(Constraint::SilkClearance, a, Some(b), Some(layer));
        let least = asked.min.unwrap_or(-1);
        let is_near = least >= 0 && one.grown(-1).nearest(other, least.max(1) as f64).is_some();
        is_near && (self.is_on_board(one) || self.is_on_board(other))
    }
}
