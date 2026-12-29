//! Which layers the areas of supplies go on.

use ecad_model::{Board, CopperUse, LayerId, LayerKind, MM, NetId, Nm, Rect};
use ecad_route::SupplyNet;
use ecad_rules::shape;

/// A net whose pads all lie within this has its area beside them. A power layer would cost it vias and gain it nothing.
const CLOSE: Nm = 15 * MM;

/// The inner layer that is there for supplies: marked or named so, without the area of another net over most of it.
pub(super) fn for_power(board: &Board) -> Option<LayerId> {
    let copper: Vec<LayerId> = board.copper().collect();
    let inner = copper.get(1..copper.len().saturating_sub(1))?;
    let is_for_power = |layer: &&LayerId| {
        let layer = &board.layers[layer.0 as usize];
        let title = layer.title.as_deref().unwrap_or_default().to_lowercase();
        layer.kind == LayerKind::Copper(CopperUse::Power) || title.contains("power") || title.contains("pwr")
    };
    let has_area = |layer: LayerId| {
        let mut areas = board
            .zones
            .iter()
            .filter(|zone| zone.keepout.is_none() && !zone.teardrop);
        areas.any(|zone| zone.layers.contains(layer))
    };
    inner
        .iter()
        .filter(is_for_power)
        .copied()
        .find(|&layer| !has_area(layer))
}

/// Whether routing everything adds areas for the supplies first, unless it's told otherwise: where a layer is there for
/// them. On a side that signals share, the areas drive signals through the ground on the other side.
pub fn has_power_layer(board: &Board) -> bool {
    for_power(board).is_some()
}

/// How a power layer is shared: the net that gets all of it, as it has most pads, and those that get islands in it.
pub(super) fn shared(board: &Board, nets: &[SupplyNet]) -> (Option<NetId>, Vec<SupplyNet>) {
    let far = nets.iter().filter(|net| !is_close(board, net.net));
    let whole = far
        .clone()
        .max_by_key(|net| places(board, net.net).count())
        .map(|net| net.net);
    let islands = far.filter(|net| Some(net.net) != whole).cloned();
    (whole, islands.collect())
}

fn is_close(board: &Board, net: NetId) -> bool {
    let extent = Rect::around(places(board, net));
    (extent.max.x - extent.min.x).max(extent.max.y - extent.min.y) <= CLOSE
}

fn places(board: &Board, net: NetId) -> impl Iterator<Item = ecad_model::Point> + '_ {
    let pads = board
        .footprints
        .iter()
        .flat_map(|part| part.pads.iter().map(move |pad| (part, pad)));
    pads.filter(move |(_, pad)| pad.net == net)
        .map(|(part, pad)| shape::pad_centre(pad, &part.place))
}

/// The outer layer with most pads of these nets.
pub(super) fn side_of_parts(board: &Board, nets: &[SupplyNet]) -> LayerId {
    let copper: Vec<LayerId> = board.copper().collect();
    let (top, bottom) = (copper[0], copper[copper.len() - 1]);
    let pads = |layer: LayerId| {
        let pads = board.footprints.iter().flat_map(|part| &part.pads);
        let its = pads.filter(|pad| pad.layers.contains(layer) && nets.iter().any(|net| net.net == pad.net));
        its.count()
    };
    if pads(bottom) > pads(top) { bottom } else { top }
}
