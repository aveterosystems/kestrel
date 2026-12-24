//! Taking items out of a sheet, and out of the groups they were in.

use std::collections::HashSet;

use crate::write::groups::{is_group, members, name};
use crate::{Error, Node, Tree};

/// Removes items of `file` from `tree`, which is that file with edits. A group that has nothing left in it goes
/// too, and leaves the group it was in.
pub(super) fn forget(file: &Tree, tree: &mut Tree, gone: &[Node]) -> Result<(), Error> {
    if gone.is_empty() {
        return Ok(());
    }
    let mut names: HashSet<String> = gone.iter().filter_map(|&n| name(n)).collect();
    let mut groups: Vec<Node> = file.root().args().filter(is_group).collect();
    let mut empty = Vec::new();
    loop {
        let left = |g: &Node| members(*g).any(|m| !names.contains(&*m.text()));
        let had = |g: &Node| members(*g).next().is_some();
        let (now, rest): (Vec<_>, Vec<_>) = groups.into_iter().partition(|g| had(g) && !left(g));
        groups = rest;
        if now.is_empty() {
            break;
        }
        names.extend(now.iter().filter_map(|&g| name(g)));
        empty.extend(now);
    }
    for node in gone.iter().chain(&empty) {
        tree.remove(node.id())?;
    }
    for member in groups.into_iter().flat_map(members) {
        if names.contains(&*member.text()) {
            tree.remove(member.id())?;
        }
    }
    Ok(())
}
