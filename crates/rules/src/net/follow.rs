//! Nets that have another name now, and settings of nets that are gone.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;

use ecad_model::Board;

use super::blocks::{self, NetBlock, What};
use super::{NetChange, name, write};
use crate::facts::Facts;
use crate::shape::Strokes;
use crate::{Rules, custom};

/// Gives the settings of nets that are called otherwise now to their new names, each as its old name and its new one.
/// `board` still has the old ones. A new name that has settings already keeps those.
pub fn rename_nets(board: &mut Board, names: &[(Arc<str>, Arc<str>)]) {
    let names: HashMap<&str, &Arc<str>> = names.iter().map(|(from, to)| (&**from, to)).collect();
    let routing = with_other_names(&board.net_routing, &names);
    if routing != *board.net_routing {
        board.net_routing = Arc::new(routing);
    }
    let Some(source) = board.custom_rules.clone() else {
        return;
    };
    let facts = Facts::new(board, Arc::default(), |_, _, _| Strokes::default(), None);
    if custom::read(&source, &facts).is_err() {
        return;
    }
    let blocks = blocks::read(&source, &facts);
    let own: Vec<&NetBlock> = blocks.iter().filter_map(of_a_net).collect();
    let is_free = |to: &str| names.contains_key(to) || own.iter().all(|block| block.net != to);
    let mut changes: Vec<(Range<usize>, String)> = vec![];
    for block in &own {
        let Some(to) = names.get(&*block.net) else { continue };
        if is_free(to) && name::can_be_written(to) {
            let at_a_part = matches!(block.asks, blocks::Asks::Neck(_));
            changes.push((block.condition.clone(), name::condition(to, at_a_part)));
            changes.extend(other_title(&source[block.name.clone()], &block.net, to).map(|t| (block.name.clone(), t)));
        }
    }
    if changes.is_empty() {
        return;
    }
    changes.sort_by_key(|(at, _)| std::cmp::Reverse(at.start));
    let mut text = source.to_string();
    for (at, to) in changes {
        text.replace_range(at, &to);
    }
    board.custom_rules = Some(text.into());
}

fn of_a_net(block: &blocks::Block) -> Option<&NetBlock> {
    match &block.what {
        What::Net(own) => Some(own),
        _ => None,
    }
}

fn with_other_names<T: Clone>(all: &BTreeMap<Arc<str>, T>, names: &HashMap<&str, &Arc<str>>) -> BTreeMap<Arc<str>, T> {
    let (moved, mut kept): (Vec<_>, BTreeMap<_, _>) = {
        let is_moved = |name: &str| {
            names
                .get(name)
                .is_some_and(|to| names.contains_key(&***to) || !all.contains_key(*to))
        };
        let (moved, kept): (Vec<_>, Vec<_>) = all.clone().into_iter().partition(|(name, _)| is_moved(name));
        (moved, kept.into_iter().collect())
    };
    kept.extend(moved.into_iter().map(|(name, value)| (names[&*name].clone(), value)));
    kept
}

/// The name of the rule for a net with another name, if the rule is called after it.
fn other_title(written: &str, from: &str, to: &str) -> Option<String> {
    let written = custom::brackets::read(written).ok()?;
    let rest = written.first()?.word()?.strip_prefix(from)?;
    let is_ours = rest.is_empty() || rest.starts_with(write::NOT_ON) || rest == write::NECK;
    is_ours.then(|| name::in_quotes(&format!("{to}{rest}")))
}

impl Rules {
    /// Nets with settings of their own that the board does not have, such as those the schematic lost.
    pub fn nets_gone(&self) -> Vec<Arc<str>> {
        let known: BTreeSet<&str> = self.board().nets.iter().map(|net| &*net.name).collect();
        let blocks = match self.problems().is_empty() {
            true => blocks::read(self.source(), &self.facts),
            false => vec![],
        };
        let ruled = blocks.iter().filter_map(of_a_net).map(|own| Arc::from(&*own.net));
        let all: BTreeSet<Arc<str>> = ruled.chain(self.board().net_routing.keys().cloned()).collect();
        all.into_iter().filter(|name| !known.contains(&**name)).collect()
    }

    /// The project without the settings of a net that is gone.
    pub fn without_net(&self, net: &str) -> Result<NetChange, String> {
        let text = write::with(self.source(), net, &Default::default(), &self.facts);
        let text = write::with_neck(&text, net, None, &self.facts);
        let mut routing = self.board().net_routing.clone();
        if routing.contains_key(net) {
            Arc::make_mut(&mut routing).remove(net);
        }
        self.changed_to(text, routing, vec![])
    }
}
