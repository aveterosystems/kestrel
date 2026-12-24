//! What is selected.

use std::collections::HashSet;

use ecad_model::NetId;
use ecad_nets::Item as Drawn;

use crate::workspace::Workspace;

/// What is selected, by position in the design. Lists are never empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Selection {
    #[default]
    Nothing,
    Net(NetId),
    Tracks(Vec<usize>),
    Vias(Vec<usize>),
    Parts(Vec<usize>),
    /// Things on the schematic that are neither a part nor a net of the design, such as a child sheet or a bus. Each
    /// goes with the use of its sheet.
    Drawn(Vec<(u32, Drawn)>),
}

impl Selection {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Nothing => 0,
            Self::Net(_) => 1,
            Self::Tracks(l) | Self::Vias(l) | Self::Parts(l) => l.len(),
            Self::Drawn(l) => l.len(),
        }
    }

    /// Both together, or the first without the second. `None` when they are different kinds of thing.
    fn with(&self, other: &Self, without: bool) -> Option<Self> {
        fn mix<T: Copy + Eq + std::hash::Hash>(a: &[T], b: &[T], without: bool) -> Vec<T> {
            let (old, new): (HashSet<_>, HashSet<_>) = (a.iter().collect(), b.iter().collect());
            let kept = a.iter().filter(|i| !without || !new.contains(i));
            let added = b.iter().filter(|i| !without && !old.contains(i));
            kept.chain(added).copied().collect()
        }
        let all = match (self, other) {
            (Self::Parts(a), Self::Parts(b)) => Self::Parts(mix(a, b, without)),
            (Self::Tracks(a), Self::Tracks(b)) => Self::Tracks(mix(a, b, without)),
            (Self::Vias(a), Self::Vias(b)) => Self::Vias(mix(a, b, without)),
            (Self::Drawn(a), Self::Drawn(b)) => Self::Drawn(mix(a, b, without)),
            _ => return None,
        };
        Some(if all.len() == 0 { Self::Nothing } else { all })
    }

    pub(crate) fn holds(&self, some: &Self) -> bool {
        self.with(some, false)
            .map_or(self == some, |all| all.len() == self.len())
    }

    /// Everything in both, or only the second when they are different kinds of thing.
    pub(crate) fn merged(&self, new: Self) -> Self {
        self.with(&new, false).unwrap_or(new)
    }

    /// The first without the second if it was in there, and with it if not.
    pub(crate) fn joined(&self, new: Self) -> Self {
        if self.holds(&new) {
            self.with(&new, true).unwrap_or_default()
        } else {
            self.merged(new)
        }
    }
}

impl Workspace {
    /// The parts, tracks or vias behind the selection, if it is of that kind.
    pub(crate) fn selected_parts(&self) -> &[usize] {
        if let Selection::Parts(p) = &self.selection {
            p
        } else {
            &[]
        }
    }

    /// The net the selection is on, if it is on just one.
    pub(crate) fn selected_net(&self) -> Option<NetId> {
        let board = &self.design.board;
        let one = |mut nets: Vec<NetId>| {
            nets.dedup();
            (nets.len() == 1).then(|| nets[0])
        };
        match &self.selection {
            Selection::Net(n) => Some(*n),
            Selection::Tracks(t) => one(t.iter().filter_map(|i| Some(board.tracks.get(*i)?.net)).collect()),
            Selection::Vias(v) => one(v.iter().filter_map(|i| Some(board.vias.get(*i)?.net)).collect()),
            _ => None,
        }
    }

    /// The nets to light: the one that is selected, or those on a bus that is.
    pub(crate) fn lit_nets(&self) -> Vec<NetId> {
        let design = &self.design;
        let net = |n: ecad_nets::Net| design.facts.net_of.get(n.0 as usize).copied();
        let nets: Vec<NetId> = match &self.selection {
            Selection::Drawn(l) => {
                let on = l.iter().filter_map(|&(at, i)| design.nets.net(at as usize, i));
                on.flat_map(|b| design.nets.members(b))
                    .filter_map(|n| net(*n))
                    .collect()
            }
            _ => self.selected_net().into_iter().collect(),
        };
        nets.into_iter().filter(|n| *n != NetId::NONE).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shift_click_adds_and_takes_away() {
        let parts = |l: &[usize]| Selection::Parts(l.to_vec());
        assert_eq!(parts(&[1, 2]).joined(parts(&[3])), parts(&[1, 2, 3]));
        assert_eq!(parts(&[1, 2]).joined(parts(&[1])), parts(&[2]));
        assert_eq!(parts(&[1]).joined(parts(&[1])), Selection::Nothing);
        assert_eq!(parts(&[1]).joined(Selection::Vias(vec![1])), Selection::Vias(vec![1]));
        assert_eq!(parts(&[4, 1]).merged(parts(&[1, 2])), parts(&[4, 1, 2]));
        assert!(parts(&[1, 2]).holds(&parts(&[2])) && !Selection::Nothing.holds(&parts(&[2])));
        assert_eq!(
            Selection::Net(NetId(1)).joined(Selection::Net(NetId(1))),
            Selection::Nothing
        );
    }
}
