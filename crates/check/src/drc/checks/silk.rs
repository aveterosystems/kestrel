//! Silkscreen that is cut off by an opening in the solder mask, or too close to something else.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_silk_clearance.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{LayerId, LayerKind, Nm, Side};
use ecad_rules::shape::{Near, Outline};
use ecad_rules::{Answer, Constraint, Item, ItemId};

use super::super::scene::{Entry, hole_of, openings};
use super::{Check, Finding, Kind, Limit, Scene, item_of, items};

pub(super) const SILK: Check = Check {
    kinds: &[Kind::SilkOverMask, Kind::SilkOverlap],
    subjects: |scene| items(scene, |scene, item| silk_layers(scene, item).next().is_some()),
    reach: |scene| scene.rules.largest(Constraint::SilkClearance),
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        for layer in silk_layers(scene, item) {
            let own = outline(scene, id, item, layer);
            if own.is_empty() || !scene.boundary.has(&own) {
                continue;
            }
            // Lines that touch without overlapping are fine.
            let own = own.grown(-1);
            let silk = Silk { id, item, layer, own };
            for other in rivals(scene, layer) {
                silk.against(scene, other, out);
            }
        }
    },
};

fn silk_layers(scene: &Scene, item: Item) -> impl Iterator<Item = LayerId> {
    let is_drawn = match item {
        Item::Text(text, _) => text.visible,
        Item::Zone(zone, _) => zone.keepout.is_none(),
        Item::Footprint(_) => false,
        _ => true,
    };
    let layers = item.layers(scene.board).iter().filter(move |_| is_drawn);
    let silk: Vec<LayerId> = layers.filter(|&l| scene.kind(l) == Some(LayerKind::Silk)).collect();
    silk.into_iter()
}

fn outline(scene: &Scene, id: ItemId, item: Item, layer: LayerId) -> Outline {
    match item {
        Item::Zone(..) => scene.fills(layer).of(id).cloned().unwrap_or_default(),
        _ => scene.rules.outline(item, layer),
    }
}

/// The layers that silkscreen is checked against: itself first, then the others of its side and the
/// edge of the board.
fn rivals(scene: &Scene, silk: LayerId) -> Vec<LayerId> {
    let side = scene.board.layers.get(silk.0 as usize).map_or(Side::Inner, |l| l.side);
    let is_rival = |kind: LayerKind, at: Side| match kind {
        LayerKind::Edge | LayerKind::Margin => true,
        LayerKind::User => false,
        _ => at == side,
    };
    let layers = scene.board.layers.iter().enumerate();
    let others = layers
        .filter(|(_, l)| is_rival(l.kind, l.side))
        .map(|(n, _)| LayerId(n as u8));
    std::iter::once(silk).chain(others.filter(|l| *l != silk)).collect()
}

/// One thing on the silkscreen.
struct Silk<'a> {
    id: ItemId,
    item: Item<'a>,
    layer: LayerId,
    own: Outline,
}

impl Silk<'_> {
    fn against(&self, scene: &Scene, layer: LayerId, out: &mut Vec<Finding>) {
        let is_told = |other: ItemId, outline: &Outline| {
            let is_told = layer == self.layer && other < self.id && scene.boundary.has(outline);
            is_told || out.iter().any(|f| f.items.contains(&other))
        };
        let clashes = self.clashes(scene, layer, &is_told);
        let kind = if is_mask(scene, layer) {
            Kind::SilkOverMask
        } else {
            Kind::SilkOverlap
        };
        out.extend(clashes.into_iter().map(|clash| {
            let finding = Finding::new(kind, [self.id, clash.other], clash.near.from)
                .on(self.layer)
                .because(&clash.asked);
            finding.measured(Limit::AtLeast(clash.least), clash.near.distance)
        }));
    }

    /// What is too near to it on a layer, without what is `known` already.
    fn clashes(&self, scene: &Scene, layer: LayerId, known: &dyn Fn(ItemId, &Outline) -> bool) -> Vec<Clash> {
        // shortcut: mask that is too narrow to stay between two openings still counts as mask here,
        // so join such openings when silkscreen on them matters to somebody.
        let is_mask = is_mask(scene, layer);
        let reach = (SILK.reach)(scene);
        let near = scene.layer(layer).near(&self.own.bounds, reach);
        let clash = |Entry { id: other, outline }: &Entry| {
            let with = scene.item(*other).filter(|_| *other != self.id)?;
            // What overlaps on the silkscreen is told as that alone.
            let on_silk = scene.layer(self.layer).of(*other).filter(|_| layer != self.layer);
            let is_known = known(*other, outline) || on_silk.is_some_and(|silk| self.own.touches(silk));
            if is_known || is_one_drawing(self.item, with) {
                return None;
            }
            let asked = scene
                .rules
                .ask(Constraint::SilkClearance, self.item, Some(with), Some(layer));
            let least = asked.min.unwrap_or(-1).max(if is_mask { 0 } else { -1 });
            if least < 0 {
                return None;
            }
            let bare = bare_part(scene, with, layer);
            let near = self
                .own
                .nearest(bare.as_ref().unwrap_or(outline), least.max(1) as f64)?;
            Some(Clash {
                other: *other,
                asked,
                least,
                near,
            })
        };
        let fills = scene.fills(layer).near(&self.own.bounds, reach);
        let mut found: Vec<Clash> = Vec::new();
        for clash in near.chain(fills).filter_map(clash) {
            // One thing can have several outlines on a layer.
            if found.iter().all(|other| other.other != clash.other) {
                found.push(clash);
            }
        }
        found
    }
}

/// Something that is too near to something on the silkscreen.
struct Clash {
    other: ItemId,
    asked: Answer,
    least: Nm,
    near: Near,
}

/// Everything that a text would be too near to on its own side of the board, once each, but for what is `left_out`.
/// `own` is its outline.
pub(in crate::drc) fn clashes(
    scene: &Scene,
    (id, item): (ItemId, Item),
    (layer, own): (LayerId, &Outline),
    left_out: &dyn Fn(ItemId) -> bool,
) -> Vec<ItemId> {
    let own = own.grown(-1);
    let silk = Silk { id, item, layer, own };
    let mut all: Vec<ItemId> = Vec::new();
    for other in rivals(scene, layer) {
        let found = silk.clashes(scene, other, &|id, _| left_out(id) || all.contains(&id));
        all.extend(found.into_iter().map(|clash| clash.other));
    }
    all
}

fn is_mask(scene: &Scene, layer: LayerId) -> bool {
    scene.kind(layer) == Some(LayerKind::Mask)
}

/// Graphics are often made of several shapes.
fn is_one_drawing(a: Item, b: Item) -> bool {
    match (a, b) {
        (Item::Shape(_, f), Item::Shape(_, g)) => f.map(std::ptr::from_ref) == g.map(std::ptr::from_ref),
        _ => false,
    }
}

/// What silkscreen is measured to, where that is not what is on the layer. Mask covers the ring of a
/// tented via, so only its hole counts. KiCad leaves the margin of openings out where the mask has no
/// least width, so silkscreen may be drawn right up to a pad.
fn bare_part(scene: &Scene, item: Item, layer: LayerId) -> Option<Outline> {
    match item {
        Item::Pad(..) if is_mask(scene, layer) && scene.board.limits.mask_min_width <= 0 => {
            Some(scene.rules.outline(item, layer))
        }
        Item::Via(via) => {
            let side = |l: LayerId| scene.board.layers.get(l.0 as usize).map(|l| l.side);
            let is_open = openings(scene.rules, via).any(|mask| side(mask) == side(layer));
            (!is_open).then(|| hole_of(item).map(|hole| (*hole).clone()))?
        }
        _ => None,
    }
}
