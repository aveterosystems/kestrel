//! Filling one area on one layer.
//!
//! The order of the steps, and the small margins in them, are those of `fillCopperZone` in KiCad's
//! `pcbnew/zone_filler.cpp`, so that a board keeps its copper when it moves between the two.
//! Copyright (C) 2014-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Tomasz Włostowski. GPL-3.0-or-later.
//!
//! - `distances`: how far to stay from each thing, by the design rules
//! - `joins`: which pads are joined to the area, and how
//! - `knockouts`: what is cut out round everything that is not
//! - `spokes`: the bridges from a pad to the copper round it
//! - `hatch`: a grid in place of solid copper, and the rings pads have in one
//! - `yields`: giving way to other areas
//! - `plain`: areas on layers without copper

mod distances;
mod hatch;
mod joins;
mod knockouts;
mod plain;
mod spokes;
mod yields;

pub(crate) use yields::{Round, yielded};

use ecad_model::{LayerId, LayerKind, Nm, PourStyle};
use ecad_rules::{ItemId, Rules};

use crate::areas::{Area, Areas, extent};
use crate::control::Control;
use crate::edge::board_edge;
use crate::items::{Entry, Nearby};
use crate::outline::{Ring, TOLERANCE};
use crate::region::{Corner, Region};
use joins::Joins;

/// Added to every clearance, so that rounding never leaves one a little too small.
pub(crate) const MARGIN: Nm = 500;

/// Copper this much under the smallest width is still wide enough.
const SLACK: Nm = 1_000;

/// What every pour of a board needs to know.
pub(crate) struct Scene<'a> {
    pub rules: &'a Rules,
    pub control: &'a Control<'a>,
    pub areas: Areas<'a>,
    pub nearby: Nearby<'a>,
    /// The board's own shape, if its edge closes.
    pub edge: Option<Region>,
    /// Nothing further from an area than this can matter to it.
    pub reach: Nm,
}

impl<'a> Scene<'a> {
    pub fn new(rules: &'a Rules, control: &'a Control<'a>) -> Self {
        Self {
            rules,
            control,
            areas: Areas::new(rules.board(), distances::go_by_place(rules)),
            nearby: Nearby::new(rules),
            edge: board_edge(rules.board()),
            reach: reach(rules),
        }
    }
}

/// Nothing further from an area than this can matter to it.
pub(crate) fn reach(rules: &Rules) -> Nm {
    distances::largest(rules) + MARGIN + TOLERANCE
}

/// One area on one layer.
#[derive(Clone, Copy)]
pub(crate) struct Site<'a> {
    pub scene: &'a Scene<'a>,
    pub area: &'a Area<'a>,
    pub layer: LayerId,
}

impl<'a> Site<'a> {
    pub fn part(&self) -> (ItemId, LayerId) {
        (self.area.id, self.layer)
    }

    fn on_copper(&self) -> bool {
        let layer = self.scene.rules.board().layers.get(self.layer.0 as usize);
        layer.is_some_and(|l| matches!(l.kind, LayerKind::Copper(_)))
    }

    /// Everything on the layer that may be near enough to matter.
    fn items(&self) -> Vec<&'a Entry<'a>> {
        let reached = self.area.bounds.grown(self.scene.reach);
        self.scene.nearby.within(&reached, self.layer)
    }

    /// The other areas near enough to matter.
    pub fn others(&self) -> impl Iterator<Item = &'a Area<'a>> {
        let reached = self.area.bounds.grown(self.scene.reach);
        self.scene.areas.others(self.area, self.layer, reached)
    }

    /// How much is taken off every side to find copper that is too thin. `None` for hardly any.
    fn half_width(&self) -> Option<Nm> {
        Some(self.area.zone.min_width / 2 - SLACK).filter(|&half| half > SLACK)
    }
}

/// The copper of an area before it gives way to other areas. `None` when it was stopped.
pub(crate) fn poured(site: &Site) -> Option<Region> {
    let scene = site.scene;
    let go_on = || (!scene.control.stopped()).then_some(());
    go_on()?;
    let outside = scene.rules.settings().fillets_go_outside;
    let extent = extent(site.area, &scene.areas, site.layer, scene.edge.as_ref(), outside);
    if !site.on_copper() {
        return Some(plain::poured(site, &extent.start));
    }
    let items = site.items();
    let joins = Joins::new(site, &items, &extent.start);
    let mut copper = extent.start.without(&joins.gaps);
    let mut rings = Region::default();
    if let PourStyle::Hatched(_) = site.area.zone.pour.style {
        rings = hatch::rings(site, &joins, &extent.start);
        copper = copper.with(&rings);
    }
    go_on()?;
    let holes = knockouts::knockouts(site, &items, &joins);
    go_on()?;
    let copper = spokes::with_spokes(site, copper, &joins, &holes).without(&holes.rings);
    go_on()?;
    let copper = widened(site, copper, rings, &holes);
    go_on()?;
    let holes: Vec<Ring> = holes.rings.into_iter().chain(joins.pad_holes()).collect();
    Some(copper.within(&extent.limit).without(&holes))
}

/// Takes away what is too thin, and lays the hatch while it is away.
fn widened(site: &Site, copper: Region, rings: Region, holes: &Region) -> Region {
    let zone = site.area.zone;
    let half = site.half_width();
    let shrunk = |r: Region| half.map_or_else(|| r.clone(), |half| r.grown(-half, Corner::Cut, TOLERANCE));
    let copper = shrunk(copper).without_specks(zone.min_width);
    let rings = shrunk(rings);
    let copper = match &site.area.zone.pour.style {
        PourStyle::Hatched(hatch) => hatch::hatched(site, hatch, copper, &rings.with(holes)),
        PourStyle::Solid if half.is_some() => copper.bridged(zone.min_width),
        PourStyle::Solid => copper,
    };
    let copper = half.map_or_else(|| copper.clone(), |half| copper.grown_tidy(half, TOLERANCE));
    copper.with(&rings)
}

/// Takes away what other areas have left too thin.
fn pruned(site: &Site, copper: Region) -> Region {
    let Some(half) = site.half_width() else { return copper };
    let zone = site.area.zone;
    let shrunk = copper.grown(-half, Corner::Cut, TOLERANCE);
    let kept = shrunk.bridged(zone.min_width).without_specks(zone.min_width);
    kept.grown_tidy(half, TOLERANCE).within(&copper)
}
