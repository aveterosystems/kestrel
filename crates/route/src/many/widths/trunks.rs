//! Supplies that many parts take. Where the ground has a layer inside the board, they run on the side with fewer pads,
//! broad and with a via at each part, so that the other side is for the signals. P. Salmony lays out the four-layer
//! boards of Phil's Lab like that.

use std::collections::BTreeSet;

use ecad_model::{Board, LayerId, NetId, Nm, Point, Rect};
use ecad_rules::shape::pad_centre;

use crate::many::board::grid::Grid;
use crate::many::board::whole;

/// So many times as wide as elsewhere they are on their own side, where next to no pads narrow them.
pub(in crate::many) const BROADER: Nm = 2;
/// With more than one pad there for so many on the other side, the signals of its own parts need that room.
const FREE: usize = 10;
/// How many times more a step of theirs costs on any other layer.
const ELSEWHERE: f32 = 3.0;
/// The signals of a part with so many pins go down through vias round it, up to so far from its pads.
const MANY_PINS: usize = 16;
const ROUND_CHIP: Nm = 2_500_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::many) struct Trunks {
    nets: BTreeSet<NetId>,
    /// Their side.
    side: Option<LayerId>,
    /// Whether that has next to no pads.
    is_free: bool,
    /// Where the signals of large parts go down.
    chips: Vec<Rect>,
}

impl Trunks {
    /// None on a board whose ground is not inside it, as both sides are for signals and ground then.
    pub fn new(board: &Board, grid_layers: &[LayerId], nets: &[NetId]) -> Self {
        let copper: Vec<LayerId> = board.copper().collect();
        let [top, inner @ .., bottom] = &copper[..] else {
            return Self::default();
        };
        let has_ground = ecad_connect::ground_layers(board)
            .iter()
            .any(|layer| inner.contains(layer));
        let pads = |layer: LayerId| {
            let all = board.footprints.iter().flat_map(|part| &part.pads);
            all.filter(|pad| pad.drill.is_none() && pad.layers.contains(layer))
                .count()
        };
        let (above, below) = (pads(*top), pads(*bottom));
        // With as many parts on both sides neither has more room.
        let side = match (2 * below < above, 2 * above < below) {
            (true, _) => Some(*bottom),
            (_, true) => Some(*top),
            _ => None,
        };
        let side = side.filter(|side| has_ground && grid_layers.contains(side));
        Self {
            nets: side.iter().flat_map(|_| nets.iter().copied()).collect(),
            side,
            is_free: side.is_some() && FREE * above.min(below) < above.max(below),
            chips: chips(board),
        }
    }

    /// Whether the signals of a large part want to go down there, which a run round it would shut in.
    pub fn is_round_chip(&self, layer: LayerId, at: Point) -> bool {
        self.side == Some(layer) && self.chips.iter().any(|chip| chip.contains(at))
    }

    pub fn has(&self, net: NetId) -> bool {
        self.nets.contains(&net)
    }

    /// Whether a net is one of them, on a side of theirs that has room for it.
    pub fn is_broad(&self, net: NetId, layer: LayerId) -> bool {
        self.is_free && self.side == Some(layer) && self.has(net)
    }

    /// What a step of theirs costs on each layer, by what one of any other net does.
    pub fn prices(&self, board: &Board, grid: &Grid, usual: &[f32]) -> (BTreeSet<NetId>, Vec<f32>) {
        let of = |(&layer, &price): (&LayerId, &f32)| match () {
            () if self.side == Some(layer) => 1.0,
            () if whole::is_outside(board, layer) => price.max(1.0) * ELSEWHERE,
            () => price,
        };
        (self.nets.clone(), grid.layers.iter().zip(usual).map(of).collect())
    }
}

fn chips(board: &Board) -> Vec<Rect> {
    let large = board.footprints.iter().filter(|part| part.pads.len() >= MANY_PINS);
    let around = large.map(|part| Rect::around(part.pads.iter().map(|pad| pad_centre(pad, &part.place))));
    around.map(|pads| pads.grown(ROUND_CHIP)).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{DesignSettings, NeckDown, mm};
    use ecad_rules::Rules;

    use super::*;
    use crate::many::widths::brushes::{Brushes, Freedom};
    use crate::sketch;
    use crate::world::World;

    /// A board with two surface pads of net 1 on top, and an area of ground on one layer.
    fn board(layers: u8, ground: u8) -> ecad_model::Board {
        let mut board = sketch::board(layers, 2);
        let pads = vec![sketch::pad(1, (0.0, 0.0)), sketch::pad(1, (40.0, 40.0))];
        board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads))]);
        Arc::make_mut(&mut board.nets)[2].name = "GND".into();
        let corners = [(0.0, 0.0), (40.0, 0.0), (40.0, 40.0), (0.0, 40.0)];
        board.zones = Arc::new(vec![Arc::new(ecad_model::Zone {
            outline: vec![corners.map(sketch::at).to_vec()],
            ..sketch::zone(2, ground, &[])
        })]);
        board
    }

    fn trunks(layers: u8, ground: u8) -> Trunks {
        let board = board(layers, ground);
        let copper: Vec<LayerId> = board.copper().collect();
        Trunks::new(&board, &copper, &[NetId(1)])
    }

    #[test]
    fn one_is_no_thinner_anywhere_than_another_supply_unless_it_has_no_way_otherwise() {
        let mut board = board(4, 1);
        let name = board.nets[1].name.clone();
        let neck = NeckDown {
            width: mm(0.15),
            longest: Nm::MAX,
        };
        Arc::make_mut(&mut board.net_routing).entry(name).or_default().neck = Some(neck);
        let layers: Vec<LayerId> = board.copper().collect();
        let trunks = Trunks::new(&board, &layers, &[NetId(1)]);
        let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Default::default());
        let world = World::new(Arc::new(rules));
        let widths = |freedom| {
            let freedom = [(NetId(1), freedom)].into();
            let brushes = Brushes::new(&world, &[NetId(1)], &layers, (&freedom, &trunks));
            let own = &brushes.of[0];
            [false, true].map(|narrow| [0, 3].map(|n| brushes.tracks[own.track(narrow)].widths[n]))
        };
        assert_eq!(widths(Freedom::Near), [[mm(0.2), mm(0.4)], [mm(0.15), mm(0.2)]]);
        assert_eq!(widths(Freedom::Far)[1], [mm(0.15), mm(0.15)]);
    }

    #[test]
    fn a_supply_runs_broad_on_the_side_without_parts_where_the_ground_is_inside() {
        let found = trunks(4, 1);
        assert!(found.is_broad(NetId(1), LayerId(3)));
        assert!(!found.is_broad(NetId(1), LayerId(0)));
        assert!(!found.is_broad(NetId(2), LayerId(3)));
    }

    #[test]
    fn one_is_as_wide_as_any_supply_where_its_side_has_parts_of_its_own() {
        let mut board = board(4, 1);
        let mut pad = sketch::pad(1, (0.0, 0.0));
        pad.layers = [LayerId(3)].into_iter().collect();
        let parts = Arc::make_mut(&mut board.footprints);
        parts.push(Arc::new(sketch::part((20.0, 0.0), vec![pad])));
        let more = (0..4).map(|n| sketch::pad(1, (f64::from(n), 5.0))).collect();
        parts.push(Arc::new(sketch::part((0.0, 0.0), more)));
        let copper: Vec<LayerId> = board.copper().collect();
        let trunks = Trunks::new(&board, &copper, &[NetId(1)]);
        assert!(trunks.has(NetId(1)) && !trunks.is_broad(NetId(1), LayerId(3)));
    }

    #[test]
    fn a_side_that_is_the_ground_itself_stays_whole() {
        assert_eq!(trunks(2, 1), Trunks::default());
        assert_eq!(trunks(4, 3), Trunks::default());
    }

    #[test]
    fn its_side_is_dear_round_a_part_with_many_pins_only() {
        let mut board = board(4, 1);
        let pads = (0..16)
            .map(|n| sketch::pad(1, (10.0 + 0.5 * f64::from(n), 10.0)))
            .collect();
        Arc::make_mut(&mut board.footprints).push(Arc::new(sketch::part((0.0, 0.0), pads)));
        let copper: Vec<LayerId> = board.copper().collect();
        let trunks = Trunks::new(&board, &copper, &[NetId(1)]);
        let is_round = |layer: u8, at| trunks.is_round_chip(LayerId(layer), sketch::at(at));
        assert!(is_round(3, (12.0, 12.4)));
        assert!(!is_round(3, (12.0, 12.6)) && !is_round(0, (12.0, 12.4)) && !is_round(3, (40.0, 40.0)));
    }
}
