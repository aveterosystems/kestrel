//! Making groups, breaking them up, and what becomes of them when things go or are copied.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::*;

use super::Error;
use super::draft::Draft;
use super::units::Units;
use crate::groups::Groups;
use crate::item::Item;

/// What KiCad calls a group of tuned tracks.
const TUNED: &str = "Tuning Pattern";

/// Puts items into one new group. Groups that are among them as a whole stay as they are inside it, and what was
/// in a group with others leaves that, unless all of them are from the same one.
pub(super) fn group(draft: &mut Draft, items: &[Item]) -> Result<(), Error> {
    if items.iter().any(|i| matches!(i, Item::Property(..))) {
        return Err(Error::Unfit("Part text is grouped with its part."));
    }
    let mut numbers = Vec::new();
    for unit in Units::each(&draft.board, items)?.all() {
        numbers.push(draft.named(unit[0]));
    }
    let board = draft.board.clone();
    let groups = Groups::on(&board);
    let tops = tops(&groups, &numbers);
    if tops.len() < 2 {
        return Err(Error::Unfit(if groups.get(*tops.first().unwrap_or(&0)).is_some() {
            "Already a group."
        } else {
            "Select at least two items to group."
        }));
    }
    let around: HashSet<Option<u32>> = tops.iter().map(|&n| groups.above(n).first().copied()).collect();
    let number = draft.number(None);
    let list = Arc::make_mut(&mut draft.board.groups);
    prune(list, &tops.iter().copied().collect());
    // Inside a group that was gone into, the new one is part of that.
    if let (1, Some(Some(outer))) = (around.len(), around.iter().next())
        && let Some(outer) = list.iter_mut().find(|g| g.src == Some(*outer))
    {
        outer.members.push(number);
    }
    list.push(Group {
        name: "".into(),
        members: tops,
        has_more: false,
        locked: false,
        src: Some(number),
        generated: None,
    });
    Ok(())
}

/// Puts tracks that were tuned into one group, with the pattern they were made by.
pub(super) fn tuned(draft: &mut Draft, members: Vec<u32>, pattern: &Arc<str>) {
    let src = Some(draft.number(None));
    Arc::make_mut(&mut draft.board.groups).push(Group {
        name: TUNED.into(),
        members,
        has_more: false,
        locked: false,
        src,
        generated: Some(pattern.clone()),
    });
}

/// Takes the outermost groups apart that are among the items as a whole. What is in them goes to the group they
/// were in. Gives the items that stay together because they are locked.
pub(super) fn ungroup(draft: &mut Draft, items: &[Item]) -> Result<Vec<Item>, Error> {
    let units = Units::each(&draft.board, items)?.all();
    let numbers: Vec<u32> = units.iter().filter_map(|u| u[0].src(&draft.board)).collect();
    let board = draft.board.clone();
    let groups = Groups::on(&board);
    let found: Vec<&Group> = tops(&groups, &numbers).iter().filter_map(|&n| groups.get(n)).collect();
    if found.is_empty() {
        return Err(Error::Unfit("Select a group first."));
    }
    let (locked, free): (Vec<&Group>, Vec<&Group>) = found.into_iter().partition(|g| g.locked);
    let list = Arc::make_mut(&mut draft.board.groups);
    for group in free {
        list.retain(|g| g.src != group.src);
        for outer in list.iter_mut() {
            if let Some(at) = outer.members.iter().position(|&m| Some(m) == group.src) {
                outer.members.splice(at..=at, group.members.iter().copied());
            }
        }
    }
    Ok(locked
        .iter()
        .filter_map(|g| g.src)
        .flat_map(|g| groups.items(g))
        .collect())
}

/// Locks or unlocks groups as a whole.
pub(super) fn lock(draft: &mut Draft, groups: &HashSet<u32>, locked: bool) {
    let is_other = |g: &Group| g.locked != locked && g.src.is_some_and(|n| groups.contains(&n));
    if draft.board.groups.iter().any(is_other) {
        let list = Arc::make_mut(&mut draft.board.groups);
        list.iter_mut().filter(|g| is_other(g)).for_each(|g| g.locked = locked);
    }
}

/// Takes what is gone out of the groups. One with nothing left in it goes too, and leaves the one it was in.
pub(super) fn leave(draft: &mut Draft, gone: &[Item]) {
    if draft.board.groups.is_empty() {
        return;
    }
    let gone: HashSet<u32> = gone.iter().filter_map(|i| i.src(&draft.board)).collect();
    if draft
        .board
        .groups
        .iter()
        .any(|g| g.members.iter().any(|m| gone.contains(m)))
    {
        prune(Arc::make_mut(&mut draft.board.groups), &gone);
    }
}

fn prune(groups: &mut Vec<Group>, gone: &HashSet<u32>) {
    let mut gone = gone.clone();
    loop {
        // One that was empty before is not ours to clear.
        let mut emptied = HashSet::new();
        for g in groups.iter_mut().filter(|g| !g.members.is_empty()) {
            g.members.retain(|m| !gone.contains(m));
            if g.members.is_empty() && !g.has_more {
                emptied.extend(g.src);
            }
        }
        if emptied.is_empty() {
            return;
        }
        groups.retain(|g| g.src.is_none_or(|n| !emptied.contains(&n)));
        gone = emptied;
    }
}

/// Copies the groups that were copied as a whole. `copies` are the numbers of things with those of their copies.
pub(super) fn copy(draft: &mut Draft, from: &Board, same: bool, copies: &[(u32, u32)]) {
    if from.groups.is_empty() {
        return;
    }
    let groups = Groups::on(from);
    let whole = groups.whole(&copies.iter().map(|c| c.0).collect());
    let mut numbers: HashMap<u32, Vec<u32>> = HashMap::new();
    copies
        .iter()
        .for_each(|&(old, new)| numbers.entry(old).or_default().push(new));
    let copied: Vec<(&Group, u32)> = from
        .groups
        .iter()
        .filter_map(|g| Some((g, g.src.filter(|n| whole.contains(n))?)))
        .collect();
    for &(_, old) in &copied {
        let number = draft.number(from.origin(Some(old)).filter(|_| same));
        numbers.insert(old, vec![number]);
    }
    for (group, old) in copied {
        let members = group.members.iter().filter_map(|m| numbers.get(m));
        let new = Group {
            members: members.flatten().copied().collect(),
            locked: false,
            src: Some(numbers[&old][0]),
            ..group.clone()
        };
        Arc::make_mut(&mut draft.board.groups).push(new);
    }
}

/// Things and groups, with the outermost group in the place of what is in it if all of that is there.
fn tops(groups: &Groups, numbers: &[u32]) -> Vec<u32> {
    let whole = groups.whole(&numbers.iter().copied().collect());
    let top = |&n: &u32| groups.above(n).into_iter().rfind(|g| whole.contains(g)).unwrap_or(n);
    let mut seen = HashSet::new();
    numbers.iter().map(top).filter(|&n| seen.insert(n)).collect()
}
