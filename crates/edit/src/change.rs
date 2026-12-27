//! What a step did, so that everything worked out from the board can catch up with it alone.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::{Board, Layer, NetRouting, NetSettings, Nm, Rect, StackLayer};

use crate::bounds::{around, reach};
use crate::command::{Outcome, has_same_classes};
use crate::item::Item;

/// The items of one step, and where they are.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Items that are still there, in order. A step that has any keeps all numbers as they were.
    pub changed: Vec<Item>,
    /// Items that are gone, in order, with the numbers they had before.
    pub removed: Vec<Item>,
    /// Items that are new or back again, in order, with the numbers they have now.
    pub added: Vec<Item>,
    /// Groups were made, broken up or locked, or have other things in them.
    pub regrouped: bool,
    /// The layer stack is another one.
    pub restacked: bool,
    /// Nets are in other classes, or classes ask for something else.
    pub reclassed: bool,
    /// The limits of the board are others.
    pub relimited: bool,
    /// Nets are shown in other colours, or their connections to route are shown or hidden.
    pub recoloured: bool,
    /// What the checks look at or ask for is other, or what they make of what they find.
    pub rechecked: bool,
    /// Nets ask for other things than they did, or the project's rules are others.
    pub reruled: bool,
    /// What documents and the user say of the needs of the layout is other.
    pub asks_other: bool,
    /// What feeds the board, what its parts take or the heat they give off is other.
    pub reloaded: bool,
    /// The design variants are others, or parts differ in them in other ways.
    pub revaried: bool,
    /// The grid or the files for making the board start somewhere else.
    pub reoriginated: bool,
    /// The page has another size, or its title block says something else.
    pub retitled: bool,
    /// The board has other copper layers, and was read again for that. No number holds, and nothing says what became of
    /// one thing or another.
    pub relayered: bool,
    /// Areas, and footprints with areas, that only have other copper, in order, with the numbers they have now.
    pub refilled: Vec<Item>,
    /// Around what changed or went, as it was, texts included. Empty when nothing was there.
    pub before: Rect,
    /// Around what changed or came, as it is now.
    pub after: Rect,
}

impl Default for Change {
    /// Nothing at all.
    fn default() -> Self {
        Self {
            changed: vec![],
            removed: vec![],
            added: vec![],
            regrouped: false,
            restacked: false,
            reclassed: false,
            relimited: false,
            recoloured: false,
            rechecked: false,
            reruled: false,
            asks_other: false,
            reloaded: false,
            revaried: false,
            reoriginated: false,
            retitled: false,
            relayered: false,
            refilled: vec![],
            before: Rect::EMPTY,
            after: Rect::EMPTY,
        }
    }
}

impl Change {
    pub(crate) fn between(old: &Board, new: &Board, changed: Vec<Item>, removed: Vec<Item>, added: Vec<Item>) -> Self {
        let all = |board: &Board, items: [&[Item]; 2]| around(items.concat().iter().map(|&i| reach(board, i)));
        Self {
            before: all(old, [&changed, &removed]),
            after: all(new, [&changed, &added]),
            regrouped: !Arc::ptr_eq(&old.groups, &new.groups) && old.groups != new.groups,
            restacked: stack_of(old) != stack_of(new) || old.spans != new.spans || old.via_rules != new.via_rules,
            reclassed: !is_same(old, new, has_same_classes),
            relimited: old.limits != new.limits,
            recoloured: !is_same(old, new, has_same_colours) || hidden_ratsnests(old) != hidden_ratsnests(new),
            rechecked: old.signal_checks != new.signal_checks
                || old.test_points != new.test_points
                || old.check_settings != new.check_settings,
            reruled: old.custom_rules != new.custom_rules || routing_rules(old) != routing_rules(new),
            asks_other: old.layout_needs != new.layout_needs,
            reloaded: old.loads != new.loads,
            revaried: is_revaried(old, new),
            reoriginated: (old.grid_origin, old.drill_origin) != (new.grid_origin, new.drill_origin),
            retitled: old.title != new.title,
            relayered: false,
            changed,
            removed,
            added,
            refilled: vec![],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.is_only_copper() && self.refilled.is_empty()
    }

    /// Whether nothing is different but the copper of areas, which follows from the rest.
    pub fn is_only_copper(&self) -> bool {
        self.touches_nothing()
            && !self.regrouped
            && !self.restacked
            && !self.reclassed
            && !self.relimited
            && !self.recoloured
            && !self.rechecked
            && !self.reruled
            && !self.asks_other
            && !self.reloaded
            && !self.relayered
            && !self.revaried
            && !self.reoriginated
            && !self.retitled
    }

    /// Whether nothing is different but how nets are shown, what the layout is said to need, the loads, where the board
    /// is measured from and its title block, which no rule or picture depends on.
    pub fn keeps_results(&self) -> bool {
        let others = Self {
            recoloured: false,
            asks_other: false,
            reloaded: false,
            reoriginated: false,
            retitled: false,
            ..self.clone()
        };
        !self.is_empty() && others.is_empty()
    }

    /// Whether areas that were filled still are. Groups, the layer stack and colours have no say in where copper runs.
    pub(crate) fn keeps_copper(&self) -> bool {
        self.touches_nothing() && !self.reclassed && !self.relimited
    }

    /// Whether everything on the board is where it was, as it was.
    pub(crate) fn touches_nothing(&self) -> bool {
        self.changed.is_empty() && self.removed.is_empty() && self.added.is_empty()
    }

    /// The number an item has after the step, or `None` when it is gone.
    pub fn follow(&self, item: Item) -> Option<Item> {
        if self.relayered {
            return None;
        }
        if let Item::Property(f, p) = item {
            let Some(Item::Footprint(f)) = self.follow(Item::Footprint(f)) else {
                return None;
            };
            return Some(Item::Property(f, p));
        }
        let gone = self.removed.partition_point(|&r| r < item);
        if self.removed.get(gone) == Some(&item) {
            return None;
        }
        let (kind, number) = split(item);
        let first = self.removed.partition_point(|&r| r < kind(0));
        let mut number = number - (gone - first) as u32;
        for &a in self.added.iter().filter(|&&a| kind(split(a).1) == a) {
            if a <= kind(number) {
                number += 1;
            } else {
                break;
            }
        }
        Some(kind(number))
    }

    /// Several changes, one after the other, as one. Where some of them delete, what changed counts as gone and back
    /// again, as a change that has any changed items keeps all numbers.
    pub(crate) fn joined(old: &Board, new: &Board, changes: &[Change]) -> Self {
        let Touched { before, after } = Touched::by(changes);
        if changes.iter().any(|change| !change.removed.is_empty()) {
            return Self::between(old, new, Vec::new(), before, after);
        }
        let was = |item: Item| changes.iter().rev().try_fold(item, |i, c| c.reversed().follow(i));
        let is = |item: Item| changes.iter().try_fold(item, |i, c| c.follow(i));
        let (changed, added) = after.into_iter().partition(|&i| was(i).is_some());
        let removed = before.into_iter().filter(|&i| is(i).is_none()).collect();
        Self::between(old, new, changed, removed, added)
    }

    /// The numbers that the areas with other copper had before.
    fn refilled_before(&self) -> impl Iterator<Item = Item> {
        let back = Self {
            removed: self.added.clone(),
            added: self.removed.clone(),
            ..Self::default()
        };
        self.refilled.iter().filter_map(move |&item| back.follow(item))
    }

    /// The change of going back.
    pub fn reversed(&self) -> Self {
        Self {
            changed: self.changed.clone(),
            removed: self.added.clone(),
            added: self.removed.clone(),
            regrouped: self.regrouped,
            restacked: self.restacked,
            reclassed: self.reclassed,
            relimited: self.relimited,
            recoloured: self.recoloured,
            rechecked: self.rechecked,
            reruled: self.reruled,
            asks_other: self.asks_other,
            reloaded: self.reloaded,
            revaried: self.revaried,
            reoriginated: self.reoriginated,
            retitled: self.retitled,
            relayered: self.relayered,
            refilled: self.refilled_before().collect(),
            before: self.after,
            after: self.before,
        }
    }
}

impl Outcome {
    /// Several as one, each worked out from the board of the one before and the first from `before`. `None` for none.
    pub fn joined(before: &Board, outcomes: &[Self]) -> Option<Self> {
        let last = outcomes.last()?;
        let changes: Vec<Change> = outcomes.iter().map(|outcome| outcome.change.clone()).collect();
        Some(Self {
            change: Change::joined(before, &last.board, &changes),
            ..last.clone()
        })
    }
}

/// What says how the board itself is made.
fn stack_of(board: &Board) -> (Nm, &[Layer], &[StackLayer]) {
    (board.thickness, &board.layers, &board.stackup)
}

/// All that several changes, one after the other, have touched.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Touched {
    /// What was there before the first of them and is not as it was, with the numbers it had then, in order.
    pub before: Vec<Item>,
    /// What is there now and was not so before, with the numbers it has now, in order.
    pub after: Vec<Item>,
}

impl Touched {
    /// Goes through the changes in both directions.
    pub fn by(changes: &[Change]) -> Self {
        let mut after = BTreeSet::new();
        for c in changes {
            after = after.into_iter().filter_map(|i| c.follow(i)).collect();
            after.extend(c.changed.iter().chain(&c.added).chain(&c.refilled));
        }
        let mut before = BTreeSet::new();
        for c in changes.iter().rev() {
            let back = c.reversed();
            before = before.into_iter().filter_map(|i| back.follow(i)).collect();
            before.extend(c.changed.iter().chain(&c.removed));
            before.extend(c.refilled_before());
        }
        Self {
            before: before.into_iter().collect(),
            after: after.into_iter().collect(),
        }
    }
}

/// The kind of an item and its number in the list of that kind.
pub(crate) fn split(item: Item) -> (fn(u32) -> Item, u32) {
    match item {
        Item::Track(n) => (Item::Track, n),
        Item::Via(n) => (Item::Via, n),
        Item::Zone(n) => (Item::Zone, n),
        Item::Footprint(n) | Item::Property(n, _) => (Item::Footprint, n),
        Item::Shape(n) => (Item::Shape, n),
        Item::Text(n) => (Item::Text, n),
    }
}

/// Whether what two boards say about nets is the same in one way, which is quick when they share it.
fn is_same(old: &Board, new: &Board, way: fn(&NetSettings, &NetSettings) -> bool) -> bool {
    Arc::ptr_eq(&old.net_settings, &new.net_settings) || way(&old.net_settings, &new.net_settings)
}

fn has_same_colours(old: &NetSettings, new: &NetSettings) -> bool {
    let colours = |settings: &NetSettings| -> Vec<_> {
        let classes = settings.classes.iter();
        classes
            .map(|class| (class.id, class.board_colour, class.sheet_colour))
            .collect()
    };
    old.colours == new.colours && colours(old) == colours(new)
}

/// The nets whose connections to route are not drawn.
fn hidden_ratsnests(board: &Board) -> Vec<&Arc<str>> {
    let nets = board.net_routing.iter().filter(|(_, own)| own.hides_ratsnest);
    nets.map(|(net, _)| net).collect()
}

/// What nets ask of their tracks, without what is only about how they are shown.
fn routing_rules(board: &Board) -> Vec<(&Arc<str>, NetRouting)> {
    let nets = board.net_routing.iter().map(|(net, own)| {
        let own = NetRouting {
            hides_ratsnest: false,
            ..own.clone()
        };
        (net, own)
    });
    nets.filter(|(_, own)| *own != NetRouting::default()).collect()
}

/// Whether the variants of two boards differ, which is quick when they share them.
fn is_revaried(old: &Board, new: &Board) -> bool {
    let (old, new) = (&old.variants, &new.variants);
    let list = !Arc::ptr_eq(&old.list, &new.list) && old.list != new.list;
    list || (!Arc::ptr_eq(&old.parts, &new.parts) && old.parts != new.parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_follows_a_deletion_and_its_undo() {
        let change = Change {
            changed: vec![],
            removed: vec![Item::Track(1), Item::Track(3), Item::Footprint(0)],
            ..Change::default()
        };
        let kept = [
            (Item::Track(0), Item::Track(0)),
            (Item::Track(2), Item::Track(1)),
            (Item::Track(4), Item::Track(2)),
            (Item::Via(5), Item::Via(5)),
            (Item::Property(2, 1), Item::Property(1, 1)),
        ];
        for (old, new) in kept {
            assert_eq!(change.follow(old), Some(new));
            assert_eq!(change.reversed().follow(new), Some(old));
        }
        for gone in [Item::Track(3), Item::Property(0, 0)] {
            assert_eq!(change.follow(gone), None);
        }
    }

    #[test]
    fn what_several_changes_touched_goes_by_the_numbers_at_either_end() {
        let change = |changed: &[Item], removed: &[Item], added: &[Item]| Change {
            changed: changed.to_vec(),
            removed: removed.to_vec(),
            added: added.to_vec(),
            ..Change::default()
        };
        let [t0, t1, t2, t3, t4] = [0, 1, 2, 3, 4].map(Item::Track);
        // Of four tracks the last is moved, the second deleted, one added at the end and moved as well.
        let all = [
            change(&[t3], &[], &[]),
            change(&[], &[t1], &[]),
            change(&[], &[], &[t3]),
            change(&[t0, t3], &[], &[]),
        ];
        let touched = Touched::by(&all);
        assert_eq!((touched.before, touched.after), (vec![t0, t1, t3], vec![t0, t2, t3]));
        // What was added and is gone again leaves no trace.
        let gone = [change(&[], &[], &[t4]), change(&[], &[t4], &[])];
        assert_eq!(Touched::by(&gone), Touched::default());
    }
    #[test]
    fn what_changed_goes_and_comes_back_where_something_is_deleted_as_well() {
        let board = Board {
            vias: Arc::new(vec![ecad_model::Via::default(); 3]),
            ..Board::default()
        };
        let [v0, v1, v2] = [0, 1, 2].map(Item::Via);
        let moved = Change {
            changed: vec![v2],
            ..Change::default()
        };
        let deleted = Change {
            removed: vec![v0],
            ..Change::default()
        };
        let joined = Change::joined(&board, &board, &[moved.clone(), deleted]);
        assert_eq!(
            (joined.changed, joined.removed, joined.added),
            (vec![], vec![v0, v2], vec![v1])
        );
        assert_eq!(Change::joined(&board, &board, &[moved]).changed, [v2]);
    }
}
