//! What is different between two boards.

use std::collections::HashMap;
use std::sync::Arc;

use crate::{Item, ItemId, Rules};
use ecad_model::{Board, LayerKind, Severity, Zone};

/// The lists of a board, each with where its items are in the other board.
type Lists = [Vec<Option<u32>>; 6];

/// What went and what came between two states of a board.
pub struct Change {
    /// From the old board to the new one.
    now: Lists,
    /// Items of the old board that are gone or not the same any more.
    pub went: Vec<ItemId>,
    /// Items of the new board that are new or not the same any more.
    pub came: Vec<ItemId>,
}

impl Change {
    /// `None` when the boards differ in what counts everywhere: layers, nets, rules, limits and the edge.
    pub fn between(old: &Board, new: &Board) -> Option<Self> {
        let is_other_board = old.thickness != new.thickness
            || old.title != new.title
            || old.variables != new.variables
            || old.cover != new.cover
            || old.layers != new.layers
            || old.stackup != new.stackup
            || old.spans != new.spans
            || old.signal_checks != new.signal_checks
            || old.test_points != new.test_points
            || old.via_rules != new.via_rules
            || !old.necks().eq(new.necks())
            || old.custom_rules != new.custom_rules
            || severities(old) != severities(new)
            || old.limits != new.limits
            || old.classes != new.classes
            || old.nets != new.nets;
        if is_other_board {
            return None;
        }
        let mut now = [
            kept(&old.tracks, &new.tracks, PartialEq::eq),
            kept(&old.vias, &new.vias, PartialEq::eq),
            kept(&old.zones, &new.zones, Arc::ptr_eq),
            kept(&old.shapes, &new.shapes, PartialEq::eq),
            kept(&old.texts, &new.texts, PartialEq::eq),
            kept(&old.footprints, &new.footprints, Arc::ptr_eq),
        ];
        let counts = [
            new.tracks.len(),
            new.vias.len(),
            new.zones.len(),
            new.shapes.len(),
            new.texts.len(),
            new.footprints.len(),
        ];
        let before = back(&now, counts);
        let mut change = Self {
            went: ItemId::all(old).filter(|&id| find(&now, id).is_none()).collect(),
            came: ItemId::all(new).filter(|&id| find(&before, id).is_none()).collect(),
            now: Lists::default(),
        };
        change.follow_fills(old, new, &mut now[2]);
        change.now = now;
        if has_edge(old, &change.went) || has_edge(new, &change.came) {
            return None;
        }
        change.add_quotes(old, new);
        Some(change)
    }

    /// Whether the change can matter far away from where it is.
    ///
    /// shortcut: when a rule looks at what is in an area or a courtyard, moving that one checks the
    /// whole board again. Find out what was and is in it once that feels slow.
    pub fn counts_elsewhere(&self, old: &Rules, new: &Rules) -> bool {
        let is_looked_into =
            |rules: &Rules, id: &ItemId| id.find(rules.board()).is_some_and(|item| rules.look_into(item));
        self.went.iter().any(|id| is_looked_into(old, id)) || self.came.iter().any(|id| is_looked_into(new, id))
    }

    /// Where an item of the old board is in the new one. A zone may have other fills there.
    pub fn now(&self, id: ItemId) -> Option<ItemId> {
        find(&self.now, id)
    }

    /// Zones that were only filled again are not the same, but still there.
    fn follow_fills(&self, old: &Board, new: &Board, zones: &mut [Option<u32>]) {
        for went in &self.went {
            let ItemId::Zone(at) = went else { continue };
            let twin = self.came.iter().find_map(|came| match came {
                ItemId::Zone(n) => is_same_but_fills(&old.zones[*at as usize], &new.zones[*n as usize]).then_some(*n),
                _ => None,
            });
            zones[*at as usize] = twin;
        }
    }

    /// Texts can show what a footprint says, such as `${U1:VALUE}`.
    fn add_quotes(&mut self, old: &Board, new: &Board) {
        let is_footprint = |id: &ItemId| matches!(id, ItemId::Footprint(_));
        if !self.went.iter().chain(&self.came).any(is_footprint) {
            return;
        }
        let quotes = |board: &Board, id: &ItemId| matches!(id.find(board), Some(Item::Text(t, _)) if t.text.contains("${") && t.text.contains(':'));
        for (board, ids) in [(old, &mut self.went), (new, &mut self.came)] {
            ids.extend(ItemId::all(board).filter(|id| quotes(board, id)));
            ids.sort_unstable();
            ids.dedup();
        }
    }
}

fn severities(board: &Board) -> Option<&HashMap<Arc<str>, Severity>> {
    board.check_settings.as_ref().map(|checks| &checks.severities)
}

fn is_same_but_fills(a: &Zone, b: &Zone) -> bool {
    let bare = |zone: &Zone| Zone {
        fills: Vec::new(),
        ..zone.clone()
    };
    a.src == b.src && a.outline == b.outline && bare(a) == bare(b)
}

fn has_edge(board: &Board, ids: &[ItemId]) -> bool {
    ids.iter().any(|id| match id.find(board) {
        Some(Item::Shape(shape, _)) => {
            let layer = board.layers.get(shape.layer.0 as usize);
            layer.is_some_and(|l| matches!(l.kind, LayerKind::Edge | LayerKind::Margin))
        }
        _ => false,
    })
}

/// How many items may be put in or taken out in one place.
const FURTHEST: usize = 1000;

/// Where each item of `old` is in `new`, if it is there. The places only go up, so that of two items
/// the first stays the first.
///
/// shortcut: after more than `FURTHEST` changes in one place the rest counts as changed, which only
/// takes longer. Look further when pasting whole boards feels slow.
fn kept<T>(old: &[T], new: &[T], same: impl Fn(&T, &T) -> bool) -> Vec<Option<u32>> {
    let is_same = |a: usize, b: usize| old.get(a).zip(new.get(b)).is_some_and(|(a, b)| same(a, b));
    let mut now = vec![None; old.len()];
    let (mut a, mut b) = (0, 0);
    while a < old.len() && b < new.len() {
        if is_same(a, b) {
            now[a] = Some(b as u32);
            (a, b) = (a + 1, b + 1);
            continue;
        }
        // Changed, taken out or put in.
        let ways = |n: usize| [(n, n), (n, 0), (0, n)];
        let next = (1..=FURTHEST).flat_map(ways).find(|(x, y)| is_same(a + x, b + y));
        let Some((x, y)) = next else { break };
        (a, b) = (a + x, b + y);
    }
    now
}

fn back(now: &Lists, counts: [usize; 6]) -> Lists {
    std::array::from_fn(|list| {
        let mut before = vec![None; counts[list]];
        for (old, new) in now[list].iter().enumerate() {
            if let Some(new) = new {
                before[*new as usize] = Some(old as u32);
            }
        }
        before
    })
}

fn find(lists: &Lists, id: ItemId) -> Option<ItemId> {
    let [tracks, vias, zones, shapes, texts, footprints] = lists;
    let at = |list: &[Option<u32>], n: u32| list.get(n as usize).copied().flatten();
    let footprint = |f: u32| at(footprints, f);
    Some(match id {
        ItemId::Track(n) => ItemId::Track(at(tracks, n)?),
        ItemId::Via(n) => ItemId::Via(at(vias, n)?),
        ItemId::Zone(n) => ItemId::Zone(at(zones, n)?),
        ItemId::Shape(n) => ItemId::Shape(at(shapes, n)?),
        ItemId::Text(n) => ItemId::Text(at(texts, n)?),
        ItemId::Footprint(f) => ItemId::Footprint(footprint(f)?),
        ItemId::Pad(f, n) => ItemId::Pad(footprint(f)?, n),
        ItemId::FootprintZone(f, n) => ItemId::FootprintZone(footprint(f)?, n),
        ItemId::FootprintShape(f, n) => ItemId::FootprintShape(footprint(f)?, n),
        ItemId::FootprintText(f, n) => ItemId::FootprintText(footprint(f)?, n),
        ItemId::PropertyText(f, n) => ItemId::PropertyText(footprint(f)?, n),
    })
}

#[cfg(test)]
mod tests {
    use super::kept;

    fn places(old: &str, new: &str) -> String {
        let (old, new): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
        let places = kept(&old, &new, PartialEq::eq).into_iter();
        places
            .map(|place| place.map_or("-".into(), |p| p.to_string()))
            .collect()
    }

    #[test]
    fn finds_what_stayed() {
        assert_eq!(places("abcdef", "abcdef"), "012345");
        assert_eq!(places("abcdef", "abXdYf"), "01-3-5");
        // Two gone and one new.
        assert_eq!(places("abcdef", "aceX"), "0-1-2-");
        assert_eq!(places("abc", "XYabc"), "234");
        assert_eq!(places("ab", ""), "--");
        assert_eq!(places("", "ab"), "");
        // Of two that change places, one counts as new.
        assert_eq!(places("ab", "ba"), "-0");
    }
}
