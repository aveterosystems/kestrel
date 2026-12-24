//! Taking items out of the file, and out of the groups they were in.

use std::collections::HashSet;

use super::Writer;
use crate::{Error, Node, Tree};

/// What an item is called in groups.
fn name(node: Node) -> Option<String> {
    let named = |n: &Node| matches!(n.head(), b"uuid" | b"tstamp" | b"id");
    Some(node.args().find(named)?.arg(0)?.text().into_owned())
}

fn members<'a>(group: Node<'a>) -> impl Iterator<Item = Node<'a>> {
    group.get("members").into_iter().flat_map(Node::args)
}

impl Writer<'_> {
    /// Removes items. A group that has nothing left in it goes too, and leaves the group it was in.
    pub fn forget(&self, tree: &mut Tree, gone: &[Node]) -> Result<(), Error> {
        if gone.is_empty() {
            return Ok(());
        }
        let mut names: HashSet<String> = gone.iter().filter_map(|&n| name(n)).collect();
        let is_group = |n: &Node| matches!(n.head(), b"group" | b"generated");
        let mut groups: Vec<Node> = self.tree.root().args().filter(is_group).collect();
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
}
