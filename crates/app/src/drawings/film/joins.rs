//! The connections still to route on the way from one state of a board to another. They follow the parts they end on,
//! and those of a net go once its copper is there.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_compare::passage::BoardPassage;
use ecad_edit::Item;
use ecad_model::{Board, NetId, Point};
use ecad_render::Ratsnest;

/// A net, and two places on it that no copper joins.
pub(crate) type Join = (NetId, Point, Point);

/// Those of both states.
pub(super) struct Joins {
    /// Of nets that get copper, as before that, with when they have it.
    before: Vec<(Join, f64)>,
    after: Vec<After>,
    end: Arc<Ratsnest>,
}

struct After {
    net: NetId,
    ends: [End; 2],
    /// When its net has its copper, if it gets any.
    from: f64,
}

#[derive(Clone, Copy)]
enum End {
    At(Point),
    /// On a pad of a part that moves or is new.
    On {
        part: usize,
        pad: usize,
    },
}

impl Joins {
    /// `before` has the nets by the numbers of the board before.
    pub(super) fn new(passage: &BoardPassage, boards: [&Board; 2], before: &[Join], after: &[Join]) -> Self {
        let pads = moving_pads(passage, boards[1]);
        let end = |net: NetId, at: Point| match pads.get(&(net, at)) {
            Some(&(part, pad)) => End::On { part, pad },
            None => End::At(at),
        };
        let after_of = |&(net, from, to): &Join| After {
            net,
            ends: [end(net, from), end(net, to)],
            from: passage.laid(net).unwrap_or(0.),
        };
        let before = before.iter().filter_map(|(net, from, to)| {
            let net = boards[1].net(&boards[0].nets.get(net.0 as usize)?.name)?;
            // Parts that move take their old connections nowhere.
            let laid = passage.laid(net).filter(|_| pads.is_empty())?;
            Some(((net, *from, *to), laid))
        });
        Self {
            before: before.collect(),
            after: after.iter().map(after_of).collect(),
            end: Arc::new(Ratsnest::new(after.iter().copied())),
        }
    }

    pub(super) fn end(&self) -> Arc<Ratsnest> {
        self.end.clone()
    }

    /// After so many seconds, with the board as it is then and what of it is there.
    pub(super) fn at(&self, seconds: f64, board: &Board, there: &[Item]) -> Arc<Ratsnest> {
        let place = |end: End| match end {
            End::At(at) => Some(at),
            End::On { part, pad } => {
                let whole = board.footprints.get(part)?;
                let is_there = there.contains(&Item::Footprint(part as u32));
                is_there.then(|| whole.place.apply(whole.pads[pad].at))
            }
        };
        let before = self
            .before
            .iter()
            .filter(|(_, laid)| seconds < *laid)
            .map(|(join, _)| *join);
        let after = self.after.iter().filter(|join| seconds >= join.from);
        let after = after.filter_map(|join| Some((join.net, place(join.ends[0])?, place(join.ends[1])?)));
        Arc::new(Ratsnest::new(before.chain(after)))
    }
}

/// The pads of the parts that move or are new, by their net and where they are in the end.
fn moving_pads(passage: &BoardPassage, board: &Board) -> HashMap<(NetId, Point), (usize, usize)> {
    let parts = passage.changed().into_iter().filter_map(|item| match item {
        Item::Footprint(part) => Some(part as usize),
        _ => None,
    });
    let pads = parts.flat_map(|part| {
        let whole = &board.footprints[part];
        let pads = whole.pads.iter().enumerate();
        pads.map(move |(pad, one)| ((one.net, whole.place.apply(one.at)), (part, pad)))
    });
    pads.collect()
}

#[cfg(test)]
mod tests {
    use ecad_model::{Footprint, LayerId, Net, Pad, Placement, Track, TrackShape};

    use super::*;

    fn part(name: &str, x: f64) -> Arc<Footprint> {
        Arc::new(Footprint {
            uuid: name.into(),
            place: Placement {
                at: Point::mm(x, 0.),
                angle: 0.,
            },
            pads: vec![Pad {
                net: NetId(1),
                ..Pad::default()
            }],
            ..Footprint::default()
        })
    }

    fn board(xs: [f64; 2], nets: &[&str], tracks: Vec<Track>) -> Board {
        let net = |name: &&str| Net {
            name: (*name).into(),
            class: 0,
        };
        Board {
            nets: Arc::new(nets.iter().map(net).collect()),
            footprints: Arc::new(vec![part("R1", xs[0]), part("R2", xs[1])]),
            tracks: Arc::new(tracks),
            ..Board::default()
        }
    }

    #[test]
    fn a_connection_follows_the_part_it_ends_on() {
        let (before, after) = (
            board([0., 50.], &["", "A"], vec![]),
            board([0., 10.], &["", "A"], vec![]),
        );
        let passage = BoardPassage::new(&before, &after).unwrap();
        let ends = |x: f64| [(NetId(1), Point::ZERO, Point::mm(x, 0.))];
        let joins = Joins::new(&passage, [&before, &after], &ends(50.), &ends(10.));
        let (now, there) = passage.at(0.);
        assert_eq!(*joins.at(0., &now, &there), Ratsnest::new(ends(50.)));
        let end = passage.seconds();
        let (now, there) = passage.at(end);
        assert_eq!(*joins.at(end, &now, &there), Ratsnest::new(ends(10.)));
    }

    #[test]
    fn a_connection_goes_once_its_net_is_laid() {
        let track = Track {
            shape: TrackShape::Line {
                start: Point::ZERO,
                end: Point::mm(10., 0.),
            },
            width: 1,
            layer: LayerId(0),
            // It has another number on the board after.
            net: NetId(2),
            locked: false,
            src: None,
        };
        let before = board([0., 10.], &["", "A"], vec![]);
        let after = board([0., 10.], &["", "B", "A"], vec![track]);
        let passage = BoardPassage::new(&before, &after).unwrap();
        let open = [(NetId(1), Point::ZERO, Point::mm(10., 0.))];
        let joins = Joins::new(&passage, [&before, &after], &open, &[]);
        let at = |seconds: f64| {
            let (now, there) = passage.at(seconds);
            joins.at(seconds, &now, &there)
        };
        assert_eq!(*at(0.), Ratsnest::new([(NetId(2), open[0].1, open[0].2)]));
        assert!(at(passage.seconds()).is_empty());
    }
}
