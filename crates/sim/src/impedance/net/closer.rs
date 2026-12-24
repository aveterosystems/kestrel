//! A closer look at one place of a net: the whole cross-section there, and whose tracks are in it.

use ecad_model::{Board, NetId, Nm, Point};

use super::copper::BoardCopper;
use super::cut::Cut;
use super::{Follower, Piece};
use crate::impedance::section::{Section, Strip};

/// What a cut across a track meets, ready for [`solve`](crate::impedance::solve).
#[derive(Clone, Debug, PartialEq)]
pub struct Cross {
    /// The track itself, then its partner where that runs beside it, then the neighbours.
    pub section: Section,
    pub has_partner: bool,
    /// The nearest track that is not of the line: its place in the section's tracks, its net, and the gap to it.
    pub neighbour: Option<(usize, NetId, Nm)>,
}

impl Follower {
    /// Cuts across the middle of each piece again. `None` where a cut meets nothing to solve.
    pub fn cross_sections(&self, board: &Board, partner: Option<NetId>, pieces: &[Piece]) -> Vec<Option<Cross>> {
        let copper = BoardCopper::new(board);
        let one = |piece: &Piece| {
            let track = board.tracks.get(piece.track).filter(|_| piece.from != piece.to)?;
            let middle = Point::new((piece.from.x + piece.to.x) / 2, (piece.from.y + piece.to.y) / 2);
            let cut = Cut {
                behind: true,
                ..Cut::new(&self.care, track, middle, piece.to - piece.from)
            };
            let meeting = cut.meeting(&self.stack, &copper, partner);
            let section = meeting.section?;
            let own = 1 + usize::from(meeting.has_partner);
            let gap = |s: &Strip| {
                let gaps = section.tracks[..own]
                    .iter()
                    .map(|t| (s.left - t.right).max(t.left - s.right));
                gaps.min().unwrap_or(Nm::MAX)
            };
            let nearest = meeting.neighbours.iter().min_by_key(|(_, strip)| gap(strip));
            let neighbour = nearest.and_then(|(net, strip)| {
                let place = section.tracks[own..].iter().position(|t| t == strip)?;
                Some((own + place, *net, gap(strip)))
            });
            Some(Cross {
                neighbour,
                has_partner: meeting.has_partner,
                section,
            })
        };
        pieces.iter().map(one).collect()
    }
}
