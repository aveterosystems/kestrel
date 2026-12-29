//! What a search sees of one width of track or one kind of via.

use super::walls::Owner;

/// How many nets keep a brush from each place, without the net itself where that is still on the grid.
#[derive(Clone, Copy)]
pub(super) struct Others<'a> {
    pub all: &'a [u16],
    /// Its own marks, and what one of them reads.
    pub own: Option<(&'a [u32], u32)>,
}

impl Others<'_> {
    /// How many others there are at a place.
    pub fn at(&self, n: usize) -> u16 {
        match (self.all[n], self.own) {
            (0, _) => 0,
            (all, Some((own, round))) if own[n] == round => all - 1,
            (all, _) => all,
        }
    }
}

/// One brush of the net, wide or narrow.
pub(super) struct Lane<'a> {
    pub owner: &'a [Owner],
    pub ways: &'a [u8],
    pub others: Others<'a>,
    /// How many times more a step costs.
    pub times: f32,
}

/// A via of the net, the usual one or the small one.
pub(super) struct Bore<'a> {
    pub owner: &'a [Owner],
    pub others: Others<'a>,
}
