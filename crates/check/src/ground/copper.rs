//! All ground copper of a board as squares, layer by layer, and where vias and pads join the layers.

use std::collections::HashMap;

use ecad_model::{Board, LayerId, LayerSet, NetId, PadKind, Point, Rect};
use ecad_nets::is_ground;
use ecad_rules::shape::outline;
use ecad_rules::{BoardEdge, Item, ItemId};
use rayon::prelude::*;

use super::grid::Grid;
use super::regions::{Regions, join, root};

pub(super) struct Copper {
    pub grid: Grid,
    /// Every copper layer, from top to bottom.
    pub layers: Vec<LayerId>,
    /// Which squares of each are ground.
    pub ground: Vec<Vec<bool>>,
    /// The squares in the middle of plated holes of the ground, and the layers of the list above that each joins.
    pub joins: HashMap<usize, LayerSet>,
    is_join: Vec<bool>,
    regions: Vec<Regions>,
    /// Which piece of ground, over all layers, each region of each layer is in.
    pieces: Vec<Vec<u32>>,
}

impl Copper {
    pub fn new(board: &Board, edge: &BoardEdge) -> Self {
        let layers: Vec<LayerId> = board.copper().collect();
        let items: Vec<Item> = ItemId::all(board)
            .filter_map(|id| id.find(board).filter(|item| is_copper_of_ground(*item, board)))
            .collect();
        let grid = Grid::over(place_of(board, edge));
        let ground: Vec<Vec<bool>> = layers
            .par_iter()
            .map(|&layer| painted(&grid, layer, &items, board))
            .collect();
        let regions: Vec<Regions> = ground
            .par_iter()
            .map(|on| Regions::new(on, grid.columns, true))
            .collect();
        let joins = joins(&grid, &layers, &ground, &items, board);
        let mut is_join = vec![false; grid.len()];
        joins.keys().for_each(|&square| is_join[square] = true);
        let pieces = pieces(&regions, &joins);
        Self {
            grid,
            layers,
            ground,
            joins,
            is_join,
            regions,
            pieces,
        }
    }

    /// Whether a hole joins layers at a square. Most squares have none, and this is quick to say so.
    pub fn has_join(&self, square: usize) -> bool {
        self.is_join[square]
    }

    /// The piece of ground at a square of a layer. Two places with the same are joined.
    pub fn piece(&self, layer: usize, square: usize) -> Option<u32> {
        let region = self.regions[layer].of(square)?;
        Some(self.pieces[layer][region as usize])
    }
}

pub(super) fn is_ground_net(board: &Board, net: NetId) -> bool {
    board.nets.get(net.0 as usize).is_some_and(|net| is_ground(&net.name))
}

fn is_copper_of_ground(item: Item, board: &Board) -> bool {
    let is_drawn = !matches!(
        item,
        Item::Footprint(_) | Item::Text(..) | Item::Zone(..) | Item::ViaHole(_)
    );
    let is_filled = matches!(item, Item::Zone(zone, _) if zone.keepout.is_none());
    let is_ground = item.net(board).is_some_and(|net| is_ground_net(board, net));
    (is_drawn || is_filled) && is_ground
}

/// What the edge encloses, or everything with copper where there is no whole edge.
fn place_of(board: &Board, edge: &BoardEdge) -> Rect {
    if edge.is_whole() {
        return edge.bounds();
    }
    let fills = board.zones.iter().flat_map(|zone| &zone.fills);
    let mut place = Rect::around(fills.flat_map(|fill| fill.outline.iter().copied()));
    board.vias.iter().for_each(|via| place.add(via.at));
    for part in board.footprints.iter() {
        part.pads.iter().for_each(|pad| place.add(part.place.apply(pad.at)));
    }
    place
}

fn painted(grid: &Grid, layer: LayerId, items: &[Item], board: &Board) -> Vec<bool> {
    let mut on = vec![false; grid.len()];
    for item in items.iter().filter(|item| item.layers(board).contains(layer)) {
        if let Item::Zone(zone, _) = item {
            for fill in zone.fills.iter().filter(|fill| fill.layer == layer) {
                grid.paint_inside(&sides(&fill.outline), &mut on);
            }
            continue;
        }
        let drawn = outline(*item, layer, board, |_, _, _| Default::default());
        drawn.parts.iter().for_each(|part| grid.paint(part, &mut on));
    }
    on
}

fn sides(ring: &[Point]) -> Vec<(Point, Point)> {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1)).collect()
}

/// Where plated holes join the ground of several layers.
fn joins(
    grid: &Grid,
    layers: &[LayerId],
    ground: &[Vec<bool>],
    items: &[Item],
    board: &Board,
) -> HashMap<usize, LayerSet> {
    let mut joins: HashMap<usize, LayerSet> = HashMap::new();
    for item in items {
        let (at, span) = match item {
            Item::Via(via) => (via.at, item.layers(board)),
            Item::Pad(part, pad) if pad.kind == PadKind::Through => {
                (part.place.apply(pad.at), layers.iter().copied().collect())
            }
            _ => continue,
        };
        let Some(square) = grid.square(at) else { continue };
        let on = (0..layers.len()).filter(|&n| span.contains(layers[n]) && ground[n][square]);
        joins.entry(square).or_default().0 |= on.map(|n| LayerId(n as u8)).collect::<LayerSet>().0;
    }
    joins.retain(|_, layers| layers.iter().count() > 1);
    joins
}

fn pieces(regions: &[Regions], joins: &HashMap<usize, LayerSet>) -> Vec<Vec<u32>> {
    let mut starts = vec![0];
    for layer in regions {
        starts.push(starts[starts.len() - 1] + layer.count as u32);
    }
    let mut leader: Vec<u32> = (0..starts[regions.len()]).collect();
    for (&square, layers) in joins {
        let on = layers.iter().filter_map(|n| {
            let n = n.0 as usize;
            Some(starts[n] + regions[n].of(square)?)
        });
        let on: Vec<u32> = on.collect();
        on.windows(2).for_each(|pair| join(&mut leader, pair[0], pair[1]));
    }
    let of_layer = |n: usize| {
        (starts[n]..starts[n + 1])
            .map(|region| root(&mut leader, region))
            .collect()
    };
    (0..regions.len()).map(of_layer).collect()
}

/// The outline of the ground areas on a layer, as squares, within the edge of the board.
pub(super) fn intended(board: &Board, edge: &BoardEdge, grid: &Grid, layer: LayerId) -> Vec<bool> {
    let mut on = vec![false; grid.len()];
    let in_parts = board.footprints.iter().flat_map(|part| &part.zones);
    let zones = board.zones.iter().chain(in_parts);
    let is_ours = |zone: &&std::sync::Arc<ecad_model::Zone>| {
        zone.keepout.is_none() && !zone.teardrop && zone.layers.contains(layer) && is_ground_net(board, zone.net)
    };
    for ring in zones.filter(is_ours).filter_map(|zone| zone.outline.first()) {
        grid.paint_inside(&sides(ring), &mut on);
    }
    if edge.is_whole() {
        let mut inside = vec![false; grid.len()];
        for ring in edge.outer() {
            grid.paint_inside(ring.sides(), &mut inside);
        }
        on.iter_mut().zip(inside).for_each(|(on, inside)| *on &= inside);
    }
    on
}
