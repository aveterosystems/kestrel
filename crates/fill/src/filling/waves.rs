//! Which areas can give way at the same time.

use std::collections::HashMap;

use super::PartId;
use crate::pour::Site;

/// The parts in groups. Those that a part gives way to are all in groups before its own.
pub(super) fn waves<'s, 'a>(sites: &'s [Site<'a>]) -> Vec<Vec<&'s Site<'a>>> {
    let mut order: Vec<&Site> = sites.iter().collect();
    // Whatever goes before is handled before, so one look back is enough.
    order.sort_by_key(|s| std::cmp::Reverse(s.area.rank()));
    let mut depths: HashMap<PartId, usize> = HashMap::new();
    let mut waves: Vec<Vec<&Site>> = Vec::new();
    for site in order {
        let before = site.others().filter(|o| o.goes_before(site.area));
        let depth = before
            .filter_map(|o| depths.get(&(o.id, site.layer)).map(|d| d + 1))
            .max();
        let depth = depth.unwrap_or(0);
        depths.insert(site.part(), depth);
        if waves.len() <= depth {
            waves.resize_with(depth + 1, Vec::new);
        }
        waves[depth].push(site);
    }
    waves
}
