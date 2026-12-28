//! One step of the history: what it takes to go back over it, and forward again.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use ecad_model::*;

use crate::change::Change;
use crate::copper::Copper;
use crate::item::Item;

/// What there is to know about a state of the board, which is there after a step or before all of them.
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    /// Tells it from every other state there has ever been.
    pub number: u64,
    /// `None` until the areas have been filled for it.
    pub copper: Option<Copper>,
    /// Which file the numbers of its things belong to, see [`History::file`].
    pub file: usize,
}

/// What it takes to reverse one change: the items as they are on the other side of it.
#[derive(Clone, Debug)]
pub(crate) struct Step {
    pub name: &'static str,
    pub label: String,
    /// The board after it.
    pub state: State,
    /// The change that led to the board as it is now.
    pub change: Change,
    /// The whole board on the other side, if it was replaced. Then nothing below counts.
    pub whole: Option<Box<Board>>,
    tracks: Held<Track>,
    vias: Held<Via>,
    zones: Held<Arc<Zone>>,
    footprints: Held<Arc<Footprint>>,
    shapes: Held<Shape>,
    texts: Held<Text>,
    dimensions: Arc<BTreeMap<u32, Dimension>>,
    nets: Arc<Vec<Net>>,
    net_settings: Arc<NetSettings>,
    limits: Arc<Limits>,
    classes: Arc<Vec<NetClass>>,
    groups: Arc<Vec<Group>>,
    made: Arc<Vec<Source>>,
    locked: Arc<HashSet<u32>>,
    free_texts: Arc<HashSet<u32>>,
    markings: Arc<BTreeMap<u32, u128>>,
    thickness: Nm,
    layers: Arc<Vec<Layer>>,
    stackup: Arc<Vec<StackLayer>>,
    spans: Arc<Vec<ViaSpan>>,
    signal_checks: Arc<SignalChecks>,
    test_points: Arc<TestPointChecks>,
    via_rules: Arc<ViaRules>,
    net_routing: Arc<BTreeMap<Arc<str>, NetRouting>>,
    layout_needs: Option<Arc<str>>,
    loads: Option<Arc<str>>,
    custom_rules: Option<Arc<str>>,
    check_settings: Option<Arc<CheckSettings>>,
    variants: Variants,
    origins: [Option<Point>; 2],
    title: Title,
}

/// The items of one list that a step touched, with the numbers they go back to.
#[derive(Clone, Debug)]
struct Held<T> {
    changed: Vec<(u32, T)>,
    removed: Vec<(u32, T)>,
}

/// Runs a macro for each kind of item with its list, as the lists all hold another type.
macro_rules! each_list {
    ($run:ident) => {
        $run!(Track, tracks);
        $run!(Via, vias);
        $run!(Zone, zones);
        $run!(Footprint, footprints);
        $run!(Shape, shapes);
        $run!(Text, texts);
    };
}

macro_rules! numbers {
    ($items:expr, $kind:ident) => {
        $items.iter().filter_map(|i| match i {
            Item::$kind(n) => Some(*n),
            _ => None,
        })
    };
}

impl Step {
    pub fn new(before: &Board, change: &Change, (name, label): (&'static str, String), number: u64) -> Self {
        macro_rules! held {
            ($kind:ident, $list:ident) => {
                Held {
                    changed: numbers!(change.changed, $kind)
                        .map(|n| (n, before.$list[n as usize].clone()))
                        .collect(),
                    removed: numbers!(change.removed, $kind)
                        .map(|n| (n, before.$list[n as usize].clone()))
                        .collect(),
                }
            };
        }
        Self {
            name,
            label,
            state: State {
                number,
                ..State::default()
            },
            change: change.clone(),
            whole: None,
            tracks: held!(Track, tracks),
            vias: held!(Via, vias),
            zones: held!(Zone, zones),
            footprints: held!(Footprint, footprints),
            shapes: held!(Shape, shapes),
            texts: held!(Text, texts),
            dimensions: before.dimensions.clone(),
            nets: before.nets.clone(),
            net_settings: before.net_settings.clone(),
            limits: before.limits.clone(),
            classes: before.classes.clone(),
            groups: before.groups.clone(),
            made: before.made.clone(),
            locked: before.locked.clone(),
            free_texts: before.free_texts.clone(),
            markings: before.markings.clone(),
            thickness: before.thickness,
            layers: before.layers.clone(),
            stackup: before.stackup.clone(),
            spans: before.spans.clone(),
            signal_checks: before.signal_checks.clone(),
            test_points: before.test_points.clone(),
            via_rules: before.via_rules.clone(),
            net_routing: before.net_routing.clone(),
            layout_needs: before.layout_needs.clone(),
            loads: before.loads.clone(),
            custom_rules: before.custom_rules.clone(),
            check_settings: before.check_settings.clone(),
            variants: before.variants.clone(),
            origins: [before.grid_origin, before.drill_origin],
            title: before.title.clone(),
        }
    }

    /// Whether a change is more of the same. What the step holds is then what it takes to reverse both.
    pub fn goes_on(&self, more: &Change, name: &str) -> bool {
        let same = self.change.changed == more.changed && self.name == name;
        let only_changes = |c: &Change| {
            let has_other_rules = c.restacked
                || c.reclassed
                || c.relimited
                || c.rechecked
                || c.reruled
                || c.asks_other
                || c.reloaded
                || c.relayered;
            c.removed.is_empty() && c.added.is_empty() && !c.regrouped && !has_other_rules
        };
        same && only_changes(&self.change) && only_changes(more) && !more.is_empty()
    }

    /// Goes back over the change, and turns the step into the one that goes forward again.
    pub fn reverse(&mut self, board: &mut Board) -> Change {
        if let Some(whole) = &mut self.whole {
            std::mem::swap(&mut **whole, board);
            return self.change.clone();
        }
        macro_rules! reverse {
            ($kind:ident, $list:ident) => {
                let gone: Vec<u32> = numbers!(self.change.added, $kind).collect();
                self.$list.reverse(&mut board.$list, &gone);
            };
        }
        each_list!(reverse);
        std::mem::swap(&mut self.dimensions, &mut board.dimensions);
        std::mem::swap(&mut self.nets, &mut board.nets);
        std::mem::swap(&mut self.net_settings, &mut board.net_settings);
        std::mem::swap(&mut self.limits, &mut board.limits);
        std::mem::swap(&mut self.classes, &mut board.classes);
        std::mem::swap(&mut self.groups, &mut board.groups);
        std::mem::swap(&mut self.made, &mut board.made);
        std::mem::swap(&mut self.locked, &mut board.locked);
        std::mem::swap(&mut self.free_texts, &mut board.free_texts);
        std::mem::swap(&mut self.markings, &mut board.markings);
        std::mem::swap(&mut self.thickness, &mut board.thickness);
        std::mem::swap(&mut self.layers, &mut board.layers);
        std::mem::swap(&mut self.stackup, &mut board.stackup);
        std::mem::swap(&mut self.spans, &mut board.spans);
        std::mem::swap(&mut self.signal_checks, &mut board.signal_checks);
        std::mem::swap(&mut self.test_points, &mut board.test_points);
        std::mem::swap(&mut self.via_rules, &mut board.via_rules);
        std::mem::swap(&mut self.net_routing, &mut board.net_routing);
        std::mem::swap(&mut self.layout_needs, &mut board.layout_needs);
        std::mem::swap(&mut self.loads, &mut board.loads);
        std::mem::swap(&mut self.custom_rules, &mut board.custom_rules);
        std::mem::swap(&mut self.check_settings, &mut board.check_settings);
        std::mem::swap(&mut self.variants, &mut board.variants);
        std::mem::swap(&mut self.origins[0], &mut board.grid_origin);
        std::mem::swap(&mut self.origins[1], &mut board.drill_origin);
        std::mem::swap(&mut self.title, &mut board.title);
        self.change = self.change.reversed();
        self.change.clone()
    }
}

impl<T: Clone> Held<T> {
    /// Puts back what the step changed or removed, and holds what stood there instead. `gone` are the
    /// numbers of what it added.
    fn reverse(&mut self, list: &mut Arc<Vec<T>>, gone: &[u32]) {
        if self.changed.is_empty() && self.removed.is_empty() && gone.is_empty() {
            return;
        }
        let list = Arc::make_mut(list);
        for (n, item) in &mut self.changed {
            std::mem::swap(item, &mut list[*n as usize]);
        }
        let removed = take_out(list, gone);
        put_in(list, std::mem::replace(&mut self.removed, removed));
    }
}

/// Takes items out by their numbers, which must be in order.
fn take_out<T>(list: &mut Vec<T>, numbers: &[u32]) -> Vec<(u32, T)> {
    let Some(&first) = numbers.first() else {
        return Vec::new();
    };
    let (mut taken, mut next) = (Vec::with_capacity(numbers.len()), numbers.iter().peekable());
    let rest = list.split_off(first as usize);
    for (n, item) in (first..).zip(rest) {
        if next.next_if_eq(&&n).is_some() {
            taken.push((n, item));
        } else {
            list.push(item);
        }
    }
    taken
}

/// Puts items in, in order, so that each has its number afterwards.
fn put_in<T>(list: &mut Vec<T>, items: Vec<(u32, T)>) {
    let Some(first) = items.first().map(|(n, _)| *n as usize) else {
        return;
    };
    let mut rest = list.split_off(first).into_iter();
    for (n, item) in items {
        let before = n as usize - list.len();
        list.extend(rest.by_ref().take(before));
        list.push(item);
    }
    list.extend(rest);
}

/// The board without the items with these numbers.
pub(crate) fn without(board: &mut Board, items: &[Item]) {
    macro_rules! remove {
        ($kind:ident, $list:ident) => {
            let numbers: Vec<u32> = numbers!(items, $kind).collect();
            if !numbers.is_empty() {
                take_out(Arc::make_mut(&mut board.$list), &numbers);
            }
        };
    }
    each_list!(remove);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_go_back_where_they_were() {
        for numbers in [&[][..], &[0], &[4], &[0, 1, 2, 3, 4], &[1, 3, 4], &[0, 2]] {
            let whole: Vec<u32> = (10..15).collect();
            let mut list = whole.clone();
            let taken = take_out(&mut list, numbers);
            assert_eq!(list.len(), 5 - numbers.len());
            assert!(taken.iter().all(|(n, v)| *v == n + 10));
            put_in(&mut list, taken);
            assert_eq!(list, whole);
        }
    }
}
