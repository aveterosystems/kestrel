//! Which copper layers are planes, which of them a track takes its return current from, and what copper a plane has
//! at a place.

use ecad_model::{CopperUse, LayerId, LayerKind, NetId, Nm, Point, Rect, StackKind};
use ecad_rules::Item;
use ecad_rules::shape::{Core, Outline, Part};

use super::super::Scene;

/// A layer is a plane when the file says it is for power, or when filled copper covers at least this share of the
/// board. KiCad marks few layers as power, so how much is filled tells the rest.
///
/// shortcut: a layer that is a plane over a part of the board only counts when that part is over half of it, look at
/// the copper under each track once boards with local planes give false findings.
const COVERED: f64 = 0.5;

/// The copper layers that are planes, and how deep each copper layer lies in the board.
pub(in crate::drc) struct Planes {
    /// By the number of the layer.
    is_plane: Vec<bool>,
    /// From the top, in nanometres, by the number of the layer. `None` for what is not copper.
    depth: Vec<Option<f64>>,
}

impl Planes {
    pub fn new(scene: &Scene) -> Self {
        let board = scene.board;
        let whole = board_area(scene);
        let is_plane = (0..board.layers.len())
            .map(|n| {
                let layer = LayerId(n as u8);
                match board.layers[n].kind {
                    LayerKind::Copper(CopperUse::Power) => true,
                    LayerKind::Copper(_) => whole > 0.0 && filled_area(scene, layer) >= COVERED * whole,
                    _ => false,
                }
            })
            .collect();
        Self {
            is_plane,
            depth: depths(scene),
        }
    }

    /// The nearest plane above a layer and the nearest below it, other than the layer itself.
    pub fn around(&self, layer: LayerId) -> [Option<LayerId>; 2] {
        let Some(own) = self.depth_of(layer) else {
            return [None; 2];
        };
        let planes = || {
            let all = self
                .depth
                .iter()
                .enumerate()
                .filter(|(n, _)| self.is_plane[*n] && *n != layer.0 as usize);
            all.filter_map(|(n, depth)| Some((LayerId(n as u8), (*depth)?)))
        };
        let above = planes().filter(|(_, d)| *d < own).max_by(|a, b| a.1.total_cmp(&b.1));
        let below = planes().filter(|(_, d)| *d > own).min_by(|a, b| a.1.total_cmp(&b.1));
        [above.map(|p| p.0), below.map(|p| p.0)]
    }

    /// The plane a track on a layer takes its return current from: the nearest, or both nearest when they are
    /// equally near, as in a stripline in the middle of its planes.
    pub fn references(&self, layer: LayerId) -> Vec<LayerId> {
        let Some(own) = self.depth_of(layer) else { return vec![] };
        let away = |plane: LayerId| self.depth_of(plane).map_or(f64::MAX, |d| (d - own).abs());
        let around: Vec<LayerId> = self.around(layer).into_iter().flatten().collect();
        let nearest = around.iter().map(|&p| away(p)).fold(f64::MAX, f64::min);
        // Within a micrometre, as sheets of the same thickness can add up to a hair apart.
        around.into_iter().filter(|&p| away(p) - nearest < 1_000.0).collect()
    }

    /// How far a layer is from the nearest plane: nanometres, or copper layers when the file has no stack.
    pub fn height(&self, layer: LayerId) -> Option<f64> {
        let own = self.depth_of(layer)?;
        let away = self
            .around(layer)
            .into_iter()
            .flatten()
            .filter_map(|p| self.depth_of(p));
        away.map(|d| (d - own).abs()).reduce(f64::min)
    }

    pub fn is_plane(&self, layer: LayerId) -> bool {
        self.is_plane.get(layer.0 as usize).copied().unwrap_or(false)
    }

    fn depth_of(&self, layer: LayerId) -> Option<f64> {
        *self.depth.get(layer.0 as usize)?
    }
}

/// The net of the filled copper that covers a place on a layer, other than that of `own`.
pub(in crate::drc) fn copper_at(scene: &Scene, layer: LayerId, at: Point, own: NetId) -> Option<NetId> {
    let fills = scene.known_layer(layer).map(|_| scene.fills(layer))?;
    let covering = fills
        .near(&Rect::around([at]), 0)
        .filter(|entry| entry.outline.contains(at));
    covering
        .filter_map(|entry| zone_net(scene, entry.id))
        .find(|&net| net != own)
}

/// The net of the nearest filled copper on a layer within `reach` of a place, other than that of `own`.
pub(in crate::drc) fn copper_near(scene: &Scene, layer: LayerId, at: Point, own: NetId, reach: Nm) -> Option<NetId> {
    let fills = scene.known_layer(layer).map(|_| scene.fills(layer))?;
    let point = Outline::new(vec![Part::new(Core::Point(at), 0.0)]);
    let near = fills.near(&Rect::around([at]), reach).filter_map(|entry| {
        let net = zone_net(scene, entry.id).filter(|&net| net != own)?;
        Some((entry.outline.nearest(&point, reach as f64)?.distance, net))
    });
    near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, net)| net)
}

fn zone_net(scene: &Scene, id: ecad_rules::ItemId) -> Option<NetId> {
    match scene.item(id)? {
        Item::Zone(zone, _) => Some(zone.net),
        _ => None,
    }
}

/// The area inside the box round the board's edge, or round all copper areas when it has none.
fn board_area(scene: &Scene) -> f64 {
    let edges = scene.boundary.edges.iter().map(|entry| entry.outline.bounds);
    let mut bounds = edges.fold(Rect::EMPTY, Rect::union);
    if bounds.is_empty() {
        let zones = scene
            .zones
            .iter()
            .flat_map(|(_, zone)| zone.outline.iter().flatten().copied());
        bounds = Rect::around(zones);
    }
    if bounds.is_empty() {
        return 0.0;
    }
    (bounds.max.x - bounds.min.x) as f64 * (bounds.max.y - bounds.min.y) as f64
}

/// What the filled copper of all areas on a layer adds up to. Fills have no holes, as cuts join them to the outside.
fn filled_area(scene: &Scene, layer: LayerId) -> f64 {
    let fills = scene.zones.iter().flat_map(|(_, zone)| &zone.fills);
    fills
        .filter(|fill| fill.layer == layer)
        .map(|fill| area(&fill.outline))
        .sum()
}

fn area(ring: &[Point]) -> f64 {
    let ends = ring.iter().zip(ring.iter().cycle().skip(1));
    let twice: f64 = ends
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum();
    twice.abs() / 2.0
}

/// How deep the middle of each copper layer is, from the stack, or by its place among the copper layers when the file
/// has no stack.
fn depths(scene: &Scene) -> Vec<Option<f64>> {
    let board = scene.board;
    let mut depth = vec![None; board.layers.len()];
    if board.stackup.is_empty() {
        for (n, layer) in board.copper().enumerate() {
            depth[layer.0 as usize] = Some(n as f64);
        }
        return depth;
    }
    let mut top = 0.0;
    for sheet in board.stackup.iter() {
        let thickness = sheet.thickness as f64;
        if let StackKind::Copper(layer) = sheet.kind
            && let Some(place) = depth.get_mut(layer.0 as usize)
        {
            *place = Some(top + thickness / 2.0);
        }
        if sheet.kind != StackKind::Finish {
            top += thickness;
        }
    }
    depth
}
