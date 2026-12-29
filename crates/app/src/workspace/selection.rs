//! What is selected.

use std::collections::HashSet;

use ecad_edit::{Change, Item};
use ecad_model::NetId;
use ecad_nets::{Item as Drawn, Page};
use ecad_render::Item as OnBoard;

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
    /// Things on the board that are not all tracks, all vias or all parts.
    Things(Vec<Item>),
    /// Things on the schematic, each with the use of its sheet.
    Drawn(Vec<(u32, Drawn)>),
}

impl Selection {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Nothing => 0,
            Self::Net(_) => 1,
            Self::Tracks(l) | Self::Vias(l) | Self::Parts(l) => l.len(),
            Self::Things(l) => l.len(),
            Self::Drawn(l) => l.len(),
        }
    }

    /// Things on the board, in the order given and each of them once.
    pub(crate) fn of(things: impl IntoIterator<Item = Item>) -> Self {
        let mut seen = HashSet::new();
        let list: Vec<Item> = things.into_iter().filter(|i| seen.insert(*i)).collect();
        let all = |number: fn(Item) -> Option<u32>| -> Option<Vec<usize>> {
            list.iter().map(|i| number(*i).map(|n| n as usize)).collect()
        };
        if list.is_empty() {
            Self::Nothing
        } else if let Some(tracks) = all(|i| if let Item::Track(n) = i { Some(n) } else { None }) {
            Self::Tracks(tracks)
        } else if let Some(vias) = all(|i| if let Item::Via(n) = i { Some(n) } else { None }) {
            Self::Vias(vias)
        } else if let Some(parts) = all(|i| if let Item::Footprint(n) = i { Some(n) } else { None }) {
            Self::Parts(parts)
        } else {
            Self::Things(list)
        }
    }

    /// Things on the sheets, each with the use of its sheet, and each once.
    pub(crate) fn on_sheets(mut list: Vec<(u32, Drawn)>) -> Self {
        let mut seen = HashSet::new();
        list.retain(|one| seen.insert(*one));
        if list.is_empty() {
            Self::Nothing
        } else {
            Self::Drawn(list)
        }
    }

    /// The things on the board that are selected. A net as a whole is not one.
    pub(crate) fn things(&self) -> Vec<Item> {
        let all = |l: &[usize], kind: fn(u32) -> Item| l.iter().map(|&n| kind(n as u32)).collect();
        match self {
            Self::Nothing | Self::Net(_) | Self::Drawn(_) => vec![],
            Self::Tracks(l) => all(l, Item::Track),
            Self::Vias(l) => all(l, Item::Via),
            Self::Parts(l) => all(l, Item::Footprint),
            Self::Things(l) => l.clone(),
        }
    }

    /// The same things after a change of the board. What was deleted is no longer in it.
    pub(crate) fn follow(&self, change: &Change) -> Self {
        match self {
            Self::Nothing | Self::Net(_) | Self::Drawn(_) => self.clone(),
            _ => Self::of(self.things().into_iter().filter_map(|i| change.follow(i))),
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
            (Self::Drawn(a), Self::Drawn(b)) => Self::Drawn(mix(a, b, without)),
            _ => {
                let (a, b) = (self.things(), other.things());
                if a.is_empty() || b.is_empty() {
                    return None;
                }
                Self::of(mix(&a, &b, without))
            }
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

/// What the drawing calls something on the board.
pub(crate) fn drawn(thing: Item) -> OnBoard {
    match thing {
        Item::Track(n) => OnBoard::Track(n),
        Item::Via(n) => OnBoard::Via(n),
        Item::Zone(n) => OnBoard::Zone(n),
        Item::Footprint(n) => OnBoard::Footprint(n),
        Item::Shape(n) => OnBoard::Shape(n),
        Item::Text(n) => OnBoard::Text(n),
        Item::Property(n, k) => OnBoard::Property(n, k),
    }
}

/// What can be edited of something that was picked: a pad is part of its footprint, for one.
pub(crate) fn editable(item: OnBoard) -> Item {
    match item {
        OnBoard::Track(n) => Item::Track(n),
        OnBoard::Via(n) => Item::Via(n),
        OnBoard::Zone(n) => Item::Zone(n),
        OnBoard::Shape(n) => Item::Shape(n),
        OnBoard::Text(n) => Item::Text(n),
        OnBoard::Property(n, k) => Item::Property(n, k),
        OnBoard::Footprint(n) | OnBoard::Pad(n, _) | OnBoard::PartZone(n, _) | OnBoard::PartText(n, _) => {
            Item::Footprint(n)
        }
    }
}

impl Workspace {
    /// The parts that are selected, on the board or by their symbols.
    pub(crate) fn selected_parts(&self) -> Vec<usize> {
        match &self.selection {
            Selection::Parts(parts) => parts.clone(),
            Selection::Drawn(list) if !self.drafting.is_behind() => {
                let mut seen = HashSet::new();
                let parts = list
                    .iter()
                    .filter_map(|&(at, item)| self.part_behind(at as usize, item));
                parts.filter(|p| seen.insert(*p)).collect()
            }
            _ => vec![],
        }
    }

    /// What of the selection is on the board.
    pub(crate) fn selected_on_board(&self) -> Vec<Item> {
        match &self.selection {
            Selection::Drawn(_) => {
                let parts = self.selected_parts().into_iter();
                parts.map(|p| Item::Footprint(p as u32)).collect()
            }
            selection => selection.things(),
        }
    }

    /// The part of the board that a symbol, or something of it, stands for in one use of its sheet.
    pub(crate) fn part_behind(&self, at: usize, item: Drawn) -> Option<usize> {
        let (Drawn::Symbol(n) | Drawn::Pin(n, _) | Drawn::Field(n, _)) = item else {
            return None;
        };
        let page = Page::new(&self.design.schematic, at)?;
        let reference = page.reference(page.sheet().symbols.get(n as usize)?);
        self.design.facts.part_of.get(reference).copied()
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
            // A part among them is on many nets.
            Selection::Things(l) if !l.iter().any(|i| matches!(i, Item::Footprint(_))) => one(l
                .iter()
                .map(|i| drawn(*i).net(board))
                .filter(|n| *n != NetId::NONE)
                .collect()),
            Selection::Drawn(l) if !self.drafting.is_behind() => {
                let on = |&(at, item): &(u32, Drawn)| self.design.nets.net(at as usize, item);
                let on: Option<Vec<_>> = l.iter().map(on).collect();
                let nets = on?
                    .into_iter()
                    .map(|n| self.design.facts.net_of.get(n.0 as usize).copied());
                one(nets.collect::<Option<_>>()?).filter(|n| *n != NetId::NONE)
            }
            _ => None,
        }
    }

    /// The nets to light: those that are being laid side by side, the one that is selected, or those on a bus that is.
    pub(crate) fn lit_nets(&self) -> Vec<NetId> {
        let laid = self.routing.nets_side_by_side();
        if !laid.is_empty() {
            return laid;
        }
        let design = &self.design;
        let net = |n: ecad_nets::Net| design.facts.net_of.get(n.0 as usize).copied();
        let nets: Vec<NetId> = match &self.selection {
            Selection::Drawn(_) if self.drafting.is_behind() => vec![],
            Selection::Drawn(l) => {
                let on = l.iter().filter_map(|&(at, i)| design.nets.net(at as usize, i));
                let nets = on.flat_map(|b| design.nets.members(b)).filter_map(|n| net(*n));
                nets.chain(self.selected_net()).collect()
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
        let mixed = parts(&[1]).joined(Selection::Vias(vec![1]));
        assert_eq!(mixed, Selection::Things(vec![Item::Footprint(1), Item::Via(1)]));
        assert_eq!(mixed.joined(parts(&[1])), Selection::Vias(vec![1]));
        let bus = Selection::Drawn(vec![(0, Drawn::Wire(1))]);
        assert_eq!(parts(&[1]).joined(bus.clone()), bus);
        assert_eq!(parts(&[4, 1]).merged(parts(&[1, 2])), parts(&[4, 1, 2]));
        assert!(parts(&[1, 2]).holds(&parts(&[2])) && !Selection::Nothing.holds(&parts(&[2])));
        assert_eq!(
            Selection::Net(NetId(1)).joined(Selection::Net(NetId(1))),
            Selection::Nothing
        );
    }
}
