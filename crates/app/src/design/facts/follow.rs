//! Keeping what is known of a design to the numbers of its board after an edit.

use std::sync::Arc;

use ecad_edit::{Change, Item};

use super::Facts;

impl Facts {
    /// The same facts with the numbers that parts have after a change. Parts that are new are not in them yet.
    pub(crate) fn follow(self: &Arc<Self>, change: &Change) -> Arc<Self> {
        let is_part = |item: &Item| matches!(item, Item::Footprint(_));
        if !change.removed.iter().chain(&change.added).any(is_part) {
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
        facts.bom.iter_mut().for_each(|line| all(&mut line.parts));
        facts.bom.retain(|line| !line.parts.is_empty());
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
