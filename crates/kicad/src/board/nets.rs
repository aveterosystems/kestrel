//! The table that numbers and names of nets are looked up in.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::NetId;

use crate::notes::Notes;
use crate::values::{new_overbars, unquoted};
use crate::{Node, Tree};

#[derive(Default)]
pub(super) struct NetTable<'a> {
    pub names: Vec<Arc<str>>,
    by_name: HashMap<&'a [u8], NetId>,
    by_number: HashMap<i64, NetId>,
}

impl<'a> NetTable<'a> {
    pub fn read(tree: &'a Tree, version: u32) -> Self {
        let mut nets = Self::default();
        nets.names.push("".into());
        nets.by_name.insert(b"", NetId::NONE);
        nets.by_number.insert(0, NetId::NONE);
        let mut has_table = false;
        for net in tree.root().all("net") {
            let (number, name) = (net.arg(0), net.arg(1));
            if let (Some(number), Some(name)) = (number.and_then(Node::integer), name) {
                let id = nets.add(name, version);
                nets.by_number.insert(number, id);
                has_table = true;
            }
        }
        if !has_table {
            // Newer files have no table, so every net has to be found where it is used.
            let nodes = (0..).map_while(|id| tree.node(id));
            for net in nodes.filter(|n| n.is_list() && n.head() == b"net") {
                if let Some(name) = net.arg(0) {
                    nets.add(name, version);
                }
            }
        }
        nets
    }

    fn add(&mut self, name: Node<'a>, version: u32) -> NetId {
        *self.by_name.entry(unquoted(name.raw())).or_insert_with(|| {
            let name = name.text();
            self.names.push(if version < 20210606 {
                new_overbars(&name).into()
            } else {
                name.into()
            });
            NetId(self.names.len() as u32 - 1)
        })
    }

    pub fn named(&self, name: Node) -> Option<NetId> {
        self.by_name.get(unquoted(name.raw())).copied()
    }

    /// The net of a track, pad or zone.
    pub fn find(&self, node: Node<'a>, notes: &mut Notes<'a>) -> NetId {
        let Some(first) = node.arg(0) else {
            return NetId::NONE;
        };
        let quoted = first.raw().starts_with(b"\"");
        let by_number = first.integer().filter(|_| !quoted).and_then(|n| self.by_number.get(&n));
        let Some(id) = by_number.copied().or_else(|| self.named(first)) else {
            notes.problem("a net that is not in the list of nets", node);
            return NetId::NONE;
        };
        // A pad gives the name as well. KiCad leaves it unconnected when the two do not agree.
        if let (Some(name), Some(_)) = (node.arg(1), by_number)
            && self.named(name) != Some(id)
        {
            notes.problem("a net number and name that do not agree", node);
            return NetId::NONE;
        }
        id
    }
}
