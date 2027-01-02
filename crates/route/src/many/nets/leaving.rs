//! How tracks leave their pads: straight, and along those that are longer than wide, before they turn. Pins are read at
//! a glance that way, and the tracks of a row of them come out side by side.

use ecad_model::{Nm, Pad, Point};
use ecad_rules::{Item, ItemId, Rules};

use crate::many::board::grid::{Grid, Place, WAYS};
use crate::many::nets::task::{Piece, inside, named};
use crate::route::straight_out;
use crate::shape::Heading;

/// How far past its edge a track goes straight on.
const STRAIGHT: Nm = 400_000;
/// How many times more a step any other way costs there, once each net has its way. Where there is no room, it still
/// goes. While nets bargain for places it takes them several times as long.
pub(in crate::many) const ASKEW: f32 = 4.0;

/// The places at the pads of a net, in order, each with the ways on that are straight there, as bits.
pub(in crate::many) type Leaving = Vec<(Place, u8)>;

pub(in crate::many) fn leaving(rules: &Rules, grid: &Grid, pieces: &[Piece]) -> Leaving {
    let board = rules.board();
    let mut places = Leaving::new();
    let items = pieces.iter().flat_map(|piece| &piece.items);
    for id in items
        .filter_map(|&item| named(item))
        .filter(|id| matches!(id, ItemId::Pad(..)))
    {
        let Some(found @ Item::Pad(_, pad)) = id.find(board) else {
            continue;
        };
        let ways = straight(pad);
        if ways == 0 {
            continue;
        }
        for (n, &layer) in grid.layers.iter().enumerate() {
            if found.layers(board).contains(layer) {
                let near = inside(grid, n, &rules.outline(found, layer).grown(STRAIGHT));
                places.extend(near.into_iter().map(|place| (place, ways)));
            }
        }
    }
    places.sort_unstable();
    places.dedup_by(|next, kept| {
        let is_same = next.0 == kept.0;
        kept.1 |= if is_same { next.1 } else { 0 };
        is_same
    });
    places
}

/// The ways straight out of a pad, as bits. None for one that is turned like none of the ways.
fn straight(pad: &Pad) -> u8 {
    let out = straight_out(pad);
    let is_straight = |&(dx, dy): &(i32, i32)| {
        let turn = out
            .axis
            .turn(Heading::of(Point::ZERO, Point::new(dx.into(), dy.into())));
        turn == 0.0 || turn == 180.0 || out.is_square && turn == 90.0
    };
    let ways = WAYS.iter().enumerate().filter(|(_, way)| is_straight(way));
    ways.map(|(n, _)| 1 << n).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_pad_is_left_at_its_ends_and_a_square_one_on_any_side() {
        let ways = |width, height, angle| {
            let pad = Pad {
                size: (width, height),
                angle,
                ..Pad::default()
            };
            straight(&pad)
        };
        let of = |some: &[(i32, i32)]| {
            let bits = WAYS.iter().enumerate().filter(|(_, way)| some.contains(way));
            bits.map(|(n, _)| 1 << n).sum::<u8>()
        };
        assert_eq!(ways(1_500, 300, 0.0), of(&[(1, 0), (-1, 0)]));
        assert_eq!(ways(1_500, 300, 270.0), of(&[(0, 1), (0, -1)]));
        assert_eq!(ways(300, 1_500, 90.0), of(&[(1, 0), (-1, 0)]));
        // Angles go round against the clock, and rows are counted from the top.
        assert_eq!(ways(1_500, 300, 45.0), of(&[(1, -1), (-1, 1)]));
        assert_eq!(ways(500, 600, 0.0), of(&WAYS[..4]));
        assert_eq!(ways(1_500, 300, 20.0), 0);
    }
}
