//! The filled copper of areas, which is in nobody's way but can be started from and ended on.

use ecad_model::{Board, LayerId, LayerSet, NetId, Point, Rect};

/// Every filled piece, by its box.
pub(super) struct Pours(Vec<(Rect, Hit)>);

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
                (Rect::around(f.outline.iter().copied()), hit)
            })
        });
        Self(pieces.collect())
    }

    pub fn at(&self, board: &Board, at: Point, layers: LayerSet, net: Option<NetId>) -> Option<Hit> {
        let fits = move |hit: &Hit| layers.contains(hit.layer) && net.is_none_or(|net| net == hit.net);
        self.all_at(board, at).find(fits)
    }

    /// Every filled piece that a place is in.
    pub fn all_at<'a>(&'a self, board: &'a Board, at: Point) -> impl Iterator<Item = Hit> + 'a {
        let near = self.0.iter().filter(move |(bounds, _)| bounds.contains(at));
        near.map(|(_, hit)| *hit).filter(move |hit| {
            let fill = &board.zones[hit.zone as usize].fills[hit.fill as usize];
            is_inside(&fill.outline, at)
        })
    }
}

fn is_inside(ring: &[Point], p: Point) -> bool {
    let crosses = |a: Point, b: Point| {
        if (a.y > p.y) == (b.y > p.y) {
            return false;
        }
        let (d, v) = (b - a, p - a);
        let side = d.x as i128 * v.y as i128 - d.y as i128 * v.x as i128;
        if d.y > 0 { side > 0 } else { side < 0 }
    };
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).filter(|(a, b)| crosses(**a, **b)).count() % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_inside_or_not() {
        let ring = [(0, 0), (10, 0), (10, 10), (5, 3), (0, 10)].map(|(x, y)| Point::new(x, y));
        assert!(is_inside(&ring, Point::new(1, 5)));
        assert!(!is_inside(&ring, Point::new(5, 8)));
        assert!(!is_inside(&ring, Point::new(11, 1)));
    }
}
