//! Which small parts belong with which large one, from the pins they are to be close to.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::{Ask, Kind, Need, Origin, Sure};

/// How many parts may stand between a small one and the one it belongs with: a capacitor is at a crystal, and that at
/// its chip. Two that name each other would go round for ever.
const MOST_STEPS: usize = 4;

/// The groups that these needs make, the large part first in each.
pub(crate) fn groups(needs: &[Need]) -> Vec<Need> {
    let mut close: BTreeMap<&Arc<str>, &Arc<str>> = BTreeMap::new();
    for need in needs {
        if let Ask::Near { what, to, .. } = &need.ask
            && *what.part() != to.part
        {
            close.entry(what.part()).or_insert(&to.part);
        }
    }
    let mut groups: BTreeMap<&Arc<str>, Vec<Arc<str>>> = BTreeMap::new();
    for &part in close.keys() {
        let steps = std::iter::successors(Some(part), |at| close.get(at).copied());
        if let Some(main) = steps.take(MOST_STEPS).last().filter(|main| *main != part) {
            groups
                .entry(main)
                .or_insert_with(|| vec![main.clone()])
                .push(part.clone());
        }
    }
    let group = |parts| Need {
        kind: Kind::Group,
        ask: Ask::Together { parts },
        reason: "Small parts belong with the one they serve.".into(),
        sure: Sure::Likely,
        origin: Origin::Found(None),
    };
    groups.into_values().map(group).collect()
}
