//! Openings in the solder mask that bare copper of two nets, so that solder can run between them.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_solder_mask.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Footprint, LayerId, LayerKind, NetId, Pad, Point, Severity};
use ecad_rules::shape::Outline;
use ecad_rules::{Constraint, Item, ItemId};

use super::super::scene::{Entry, has_no_copper, layer_of};
use super::copper::is_free;
use super::{Check, Finding, Kind, Scene, item_of, items};

pub(super) const BRIDGES: Check = Check {
    kinds: &[Kind::MaskBridge],
    subjects: |scene| items(scene, |scene, item| mask_layers(scene, item).next().is_some()),
    reach: |scene| web(scene).max(gap(scene)),
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        if has_no_copper(scene.board, item) {
            return;
        }
        for mask in mask_layers(scene, item) {
            let side = scene.board.layers[mask.0 as usize].side;
            let copper = layer_of(scene.board, LayerKind::Copper(Default::default()), side);
            if let (Some(own), Some(copper)) = (scene.layer(mask).of(id), copper) {
                let opening = Opening {
                    id,
                    item,
                    mask,
                    copper,
                    own,
                };
                opening.check(scene, out);
            }
        }
    },
};

/// The least width of mask that holds between two openings.
fn web(scene: &Scene) -> ecad_model::Nm {
    scene.board.limits.mask_min_width
}

/// How far openings have to stay away from other copper.
fn gap(scene: &Scene) -> ecad_model::Nm {
    scene.rules.settings().limits.mask_to_copper.unwrap_or(0)
}

fn mask_layers<'a>(scene: &'a Scene, item: Item<'a>) -> impl Iterator<Item = LayerId> + use<'a> {
    let own: Vec<LayerId> = match item {
        Item::Via(v) => super::super::scene::openings(scene.rules, v).collect(),
        Item::Footprint(_) | Item::Zone(..) => Vec::new(),
        Item::Text(t, _) if !t.visible => Vec::new(),
        _ => item.layers(scene.board).iter().collect(),
    };
    own.into_iter().filter(|&l| scene.kind(l) == Some(LayerKind::Mask))
}

/// One opening on one side.
struct Opening<'a> {
    id: ItemId,
    item: Item<'a>,
    mask: LayerId,
    copper: LayerId,
    own: &'a Outline,
}

/// Copper that an opening bares, and where.
struct Bared<'a> {
    id: ItemId,
    item: Item<'a>,
    at: Point,
    /// It has an opening of its own, which runs into this one.
    is_open: bool,
}

impl<'a> Opening<'a> {
    fn check(&self, scene: &Scene<'a>, out: &mut Vec<Finding>) {
        let bared = self.bared(scene);
        let Some((id, item)) = self.copper_of(scene, self.id, self.item) else {
            self.check_bare(scene, &bared, out);
            return;
        };
        for one in bared {
            // The first of the two in the board's lists tells about two openings.
            let is_told = one.is_open && one.id < id;
            if !is_told && one.id != id && !may_share(scene, item, one.item, self.mask) {
                out.push(Finding::new(Kind::MaskBridge, [id, one.id], one.at).on(self.mask));
            }
        }
    }

    /// An opening that belongs to no copper may bare one net, but not two.
    fn check_bare(&self, scene: &Scene, bared: &[Bared], out: &mut Vec<Finding>) {
        let own = self.item.footprint();
        if own.is_some_and(|f| allows_bridges(scene, f)) || is_ignored(scene, self.item, self.mask) {
            return;
        }
        let net = |b: &Bared| b.item.net(scene.board).filter(|&net| net != NetId::NONE);
        let mut on_nets: Vec<&Bared> = bared.iter().filter(|b| net(b).is_some()).collect();
        on_nets.sort_by_key(|b| b.id);
        let Some((first, others)) = on_nets.split_first() else {
            return;
        };
        let mut told = vec![net(first)];
        for other in others {
            let is_in_own = |b: &Bared| own.is_some_and(|f| b.item.footprint().is_some_and(|g| std::ptr::eq(f, g)));
            let is_tied = is_in_own(first) && is_in_own(other) && are_tied(first.item, other.item);
            if !told.contains(&net(other)) && !is_tied {
                told.push(net(other));
                let items = [self.id, first.id, other.id];
                out.push(Finding::new(Kind::MaskBridge, items, other.at).on(self.mask));
            }
        }
    }

    /// The copper an opening is for. A track or drawing with an opening is in the board twice, and
    /// both come from one place in the file.
    fn copper_of(&self, scene: &Scene<'a>, id: ItemId, item: Item<'a>) -> Option<(ItemId, Item<'a>)> {
        match item {
            Item::Pad(..) if is_free(scene, item) => None,
            Item::Pad(_, p) => p.layers.contains(self.copper).then_some((id, item)),
            Item::Via(_) => Some((id, item)),
            _ => {
                let outline = scene.layer(self.mask).of(id)?;
                let twins = scene.layer(self.copper).near(&outline.bounds, 0);
                twins.filter_map(|e| Some((e.id, scene.item(e.id)?))).find(|(_, twin)| {
                    let src = item.source();
                    src.is_some() && twin.source() == src
                })
            }
        }
    }

    fn bared(&self, scene: &Scene<'a>) -> Vec<Bared<'a>> {
        let mut bared: Vec<Bared> = Vec::new();
        for Entry { id, outline } in scene.layer(self.mask).near(&self.own.bounds, web(scene)) {
            let item = scene
                .item(*id)
                .filter(|i| *id != self.id && !has_no_copper(scene.board, *i));
            let copper = item.and_then(|item| self.copper_of(scene, *id, item));
            // Free pads have copper, though they count as openings alone.
            let is_free = item.is_some_and(|item| is_free(scene, item));
            let copper = copper.or(item.filter(|_| is_free).map(|item| (*id, item)));
            let Some((id, item)) = copper else { continue };
            if let Some(near) = self.own.nearest(outline, web(scene).max(1) as f64) {
                let (at, is_open) = (near.to, !is_free);
                bared.push(Bared { id, item, at, is_open });
            }
        }
        let copper = scene.layer(self.copper).near(&self.own.bounds, gap(scene));
        for Entry { id, outline } in copper.chain(scene.fills(self.copper).near(&self.own.bounds, gap(scene))) {
            let Some(item) = scene.item(*id).filter(|i| !has_no_copper(scene.board, *i)) else {
                continue;
            };
            let is_known = *id == self.id || bared.iter().any(|b| b.id == *id);
            if is_known || mask_layers(scene, item).any(|l| l == self.mask) {
                continue;
            }
            if let Some(near) = self.own.nearest(outline, gap(scene).max(1) as f64) {
                let (at, is_open) = (near.to, false);
                bared.push(Bared {
                    id: *id,
                    item,
                    at,
                    is_open,
                });
            }
        }
        bared
    }
}

fn allows_bridges(scene: &Scene, f: &Footprint) -> bool {
    let details = f.src.and_then(|src| scene.rules.settings().footprints.get(&src));
    details.is_some_and(|d| d.mask_bridges)
}

fn is_ignored(scene: &Scene, item: Item, mask: LayerId) -> bool {
    let asked = scene.rules.ask(Constraint::BridgedMask, item, None, Some(mask));
    asked.severity == Some(Severity::Ignore)
}

/// Whether solder may run between two pieces of copper.
fn may_share(scene: &Scene, a: Item, b: Item, mask: LayerId) -> bool {
    let nets = [a, b].map(|item| item.net(scene.board));
    if nets[0] == nets[1] && nets[0].is_some_and(|net| net != NetId::NONE) {
        return true;
    }
    let (f, g) = (a.footprint(), b.footprint());
    let are_in_one = f.zip(g).is_some_and(|(f, g)| std::ptr::eq(f, g));
    if are_in_one && (scene.rules.settings().mask_bridges_in_footprints || are_tied(a, b)) {
        return true;
    }
    if [f, g].into_iter().flatten().any(|f| allows_bridges(scene, f)) {
        return true;
    }
    let ties = [(a, nets[1]), (b, nets[0])];
    let is_tied = |(item, net): (Item, Option<NetId>)| {
        let is_tie = item.footprint().is_some_and(|f| !f.net_ties.is_empty());
        is_tie && net.is_none_or(|net| scene.rules.is_tied(item, net))
    };
    ties.into_iter().any(is_tied) || (is_ignored(scene, a, mask) && is_ignored(scene, b, mask))
}

/// Whether two parts of one footprint are one pad, or are joined by a net tie.
fn are_tied(a: Item, b: Item) -> bool {
    let in_group = |f: &Footprint, pads: &[&Pad]| {
        let mut groups = f.net_ties.iter();
        groups.any(|group| pads.iter().all(|p| group.contains(&p.number)))
    };
    match (a, b) {
        (Item::Pad(f, p), Item::Pad(_, q)) => (!p.number.is_empty() && p.number == q.number) || in_group(f, &[p, q]),
        (Item::Pad(f, p), Item::Shape(..)) | (Item::Shape(..), Item::Pad(f, p)) => in_group(f, &[p]),
        _ => false,
    }
}
