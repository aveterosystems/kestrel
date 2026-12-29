//! The filled copper of areas, which is in nobody's way but can be started from and ended on.

use std::sync::OnceLock;

use ecad_model::{Board, LayerId, LayerSet, NetId, Point, Rect};
use ecad_rules::shape::Area;

/// Every filled piece, by its box, with its outline once something has asked for it.
pub(super) struct Pours(Vec<(Rect, Hit, OnceLock<Area>)>);

/// A filled piece of an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub zone: u32,
    pub fill: u32,
    pub layer: LayerId,
    pub net: NetId,
}

impl Pours {
    pub fn new(board: &Board) -> Self {
        let zones = (0..).zip(board.zones.iter());
        let pieces = zones.flat_map(|(zone, z)| {
            let fills = (0..).zip(&z.fills);
            fills.map(move |(fill, f)| {
                let hit = Hit {
                    zone,
                    fill,
                    layer: f.layer,
                    net: z.net,
                };
                (Rect::around(f.outline.iter().copied()), hit, OnceLock::new())
            })
        });
        Self(pieces.collect())
    }

    pub fn at(&self, board: &Board, at: Point, layers: LayerSet, net: Option<NetId>) -> Option<Hit> {
        let fits = |hit: &Hit| layers.contains(hit.layer) && net.is_none_or(|net| net == hit.net);
        self.those_at(board, at, fits).next()
    }

    /// Every filled piece that a place is in.
    pub fn all_at<'a>(&'a self, board: &'a Board, at: Point) -> impl Iterator<Item = Hit> + 'a {
        self.those_at(board, at, |_| true)
    }

    fn those_at<'a>(
        &'a self,
        board: &'a Board,
        at: Point,
        fits: impl Fn(&Hit) -> bool + 'a,
    ) -> impl Iterator<Item = Hit> + 'a {
        let near = self
            .0
            .iter()
            .filter(move |(bounds, hit, _)| bounds.contains(at) && fits(hit));
        let holds = near.filter(move |(_, hit, area)| {
            let outline = || board.zones[hit.zone as usize].fills[hit.fill as usize].outline.clone();
            area.get_or_init(|| Area::new(vec![outline()])).contains(at)
        });
        holds.map(|(_, hit, _)| *hit)
    }
}
