//! The pieces that the copper of a net is in.

use ecad_model::NetId;

use crate::item::Slot;
use crate::items::Items;

/// Finds the clusters of the nets that `wanted` marks, in the order of their first items on the
/// board. Net 0 has none.
pub(crate) fn clusters(items: &mut Items, wanted: &[bool]) -> Vec<(NetId, Vec<Vec<Slot>>)> {
    let mut members: Vec<Vec<Slot>> = vec![Vec::new(); wanted.len()];
    for (slot, item) in items.iter() {
        let net = item.carried.0 as usize;
        if net != 0 && wanted.get(net) == Some(&true) {
            members[net].push(slot);
        }
    }
    let mut seen = vec![false; items.len()];
    let mut out = Vec::new();
    for (net, mut slots) in members.into_iter().enumerate() {
        if wanted[net] && net != 0 {
            slots.sort_unstable_by_key(|&slot| items[slot].id);
            out.push((NetId(net as u32), split(items, &slots, &mut seen)));
        }
    }
    out
}

fn split(items: &mut Items, members: &[Slot], seen: &mut [bool]) -> Vec<Vec<Slot>> {
    let mut clusters = Vec::new();
    for &start in members {
        if std::mem::replace(&mut seen[start as usize], true) {
            continue;
        }
        let mut cluster = vec![start];
        let mut next = 0;
        while let Some(&slot) = cluster.get(next) {
            next += 1;
            for (other, _) in items.connected(slot) {
                if !std::mem::replace(&mut seen[other as usize], true) {
                    cluster.push(other);
                }
            }
        }
        cluster.sort_unstable_by_key(|&slot| items[slot].id);
        for &slot in &cluster {
            items[slot].cluster = clusters.len() as u32;
        }
        clusters.push(cluster);
    }
    clusters
}
