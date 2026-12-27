//! Keeping what is known of a design to the numbers of its board after an edit.

use std::sync::Arc;

use ecad_edit::{Change, Item};

use super::Facts;

impl Facts {
    /// The same facts with the numbers that parts have after a change. Parts that are new are not in them yet.
    pub(crate) fn follow(self: &Arc<Self>, change: &Change) -> Arc<Self> {
        let parts = |items: &[Item]| -> Vec<Item> {
            let parts = items.iter().filter(|item| matches!(item, Item::Footprint(_)));
            parts.copied().collect()
        };
        // A part that was moved with its tracks counts as gone and back again.
        if !change.relayered && parts(&change.removed) == parts(&change.added) {
            return self.clone();
        }
        let now = |part: usize| match change.follow(Item::Footprint(part as u32))? {
            Item::Footprint(n) => Some(n as usize),
            _ => None,
        };
        let all = |parts: &mut Vec<usize>| {
            parts.retain_mut(|p| now(*p).map(|n| *p = n).is_some());
        };
        let mut facts = (**self).clone();
        all(&mut facts.part_list);
        facts.test_points.retain_mut(|(p, _)| now(*p).map(|n| *p = n).is_some());
        for net in &mut facts.nets {
            net.pins.retain_mut(|(p, _)| now(*p).map(|n| *p = n).is_some());
        }
        facts.part_of = facts
            .part_of
            .into_iter()
            .filter_map(|(name, p)| Some((name, now(p)?)))
            .collect();
        Arc::new(facts)
    }
}
