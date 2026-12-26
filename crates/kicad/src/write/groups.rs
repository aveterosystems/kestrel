//! Groups. The file names what is in them by uuid, and the board by number.

use std::collections::{HashMap, HashSet};

use ecad_model::*;

use super::fragment::Fragment;
use super::motion::Motion;
use super::names::alike;
use super::place::rank;
use super::points::{move_points, points_of};
use super::thing::{Thing, Things};
use super::{UNSAVED, Writer};
use crate::{Error, Node, Tree, quote};

/// What an item is called in groups.
pub(super) fn name(node: Node) -> Option<String> {
    let name = node.args().filter(is_name).last()?.arg(0)?.text().into_owned();
    // Old files have only zeros where there is none.
    name.bytes().any(|b| !matches!(b, b'0' | b'-')).then_some(name)
}

/// Whether an item has a place for its name, which may be only zeros.
pub(super) fn has_name(node: Node) -> bool {
    node.args().any(|n| is_name(&n))
}

fn is_name(node: &Node) -> bool {
    matches!(node.head(), b"uuid" | b"tstamp" | b"id")
}

/// Tracks that were made together, such as those that give a net its length, are a group as well.
pub(super) fn is_group(node: &Node) -> bool {
    matches!(node.head(), b"group" | b"generated")
}

pub(super) fn members<'a>(group: Node<'a>) -> impl Iterator<Item = Node<'a>> {
    group.get("members").into_iter().flat_map(Node::args)
}

/// Both boards, and the names of what is new on the second.
pub(super) struct Named<'a> {
    pub before: &'a Things<'a>,
    pub after: &'a Things<'a>,
    pub new: HashMap<u32, String>,
}

impl Writer<'_> {
    /// Everything that needs a name, as it is in a group that is new or has changed.
    pub fn newly_grouped(&self) -> HashSet<u32> {
        let old = by_number(self.old);
        let changed = |g: &&Group| g.src.and_then(|n| old.get(&n)) != Some(g);
        let groups = self.new.groups.iter().filter(changed);
        groups.flat_map(|g| &g.members).copied().collect()
    }

    /// Changes the groups in the file, and gives the texts of new ones with the rank they go by.
    pub fn regroup(&self, tree: &mut Tree, named: &Named) -> Result<Vec<(u8, String)>, Error> {
        let (old, new) = (by_number(self.old), by_number(self.new));
        for &gone in old.keys().filter(|n| !new.contains_key(n)) {
            tree.remove(gone)?;
        }
        let mut added = Vec::new();
        for group in self.new.groups.iter() {
            let src = group.src.ok_or(UNSAVED)?;
            if let Some(before) = old.get(&src) {
                let motion = self.motion(src, before, group, named)?;
                if *before != group || motion.is_some() {
                    let node = self.node(src)?;
                    let mut f = Fragment::of(self.tree, node)?;
                    self.change_group(&mut f, node, [before, group], motion, named)?;
                    tree.edit(node.span(), f.finish()?)?;
                }
                continue;
            }
            let origin = self.new.origin(Some(src));
            added.push(match origin.and_then(|n| Some((n, old.get(&n)?))) {
                Some((origin, before)) => {
                    let node = self.node(origin)?;
                    let motion = self.motion(origin, before, group, named)?;
                    let mut f = Fragment::of(self.tree, node)?;
                    self.change_group(&mut f, node, [before, group], motion, named)?;
                    let word = node.get("uuid").or_else(|| node.get("id")).and_then(|n| n.arg(0));
                    let word = word.ok_or(UNSAVED)?;
                    f.replace(word, &alike(word, &self.uuids.make(src, 0)))?;
                    (rank(node.head()), f.finish()?)
                }
                None if group.generated.is_some() => (rank(b"generated"), self.fresh_group(group, src, named)?),
                None => (rank(b"group"), self.fresh_group(group, src, named)?),
            });
        }
        Ok(added)
    }

    /// How a generated group moved as a whole. It says itself where it is, which a plain one does not.
    fn motion(&self, node: u32, old: &Group, new: &Group, named: &Named) -> Result<Option<Motion>, Error> {
        if self.node(node)?.head() != b"generated" || old.members.len() != new.members.len() {
            return Ok(None);
        }
        let points = |things: &Things, group: &Group| -> Vec<Point> {
            let all = group.members.iter().filter_map(|n| things.by_src.get(n));
            all.flat_map(places).collect()
        };
        let (was, is) = (points(named.before, old), points(named.after, new));
        if was == is {
            return Ok(None);
        }
        Ok(Motion::between(&was, &is))
    }

    /// Changes the text of the first group so that it is the second.
    fn change_group(
        &self,
        f: &mut Fragment,
        node: Node,
        [old, new]: [&Group; 2],
        motion: Option<Motion>,
        named: &Named,
    ) -> Result<(), Error> {
        if old.name != new.name {
            return Err(UNSAVED);
        }
        if old.locked != new.locked {
            self.names.flag(f, node, "locked", new.locked)?;
        }
        if old.members != new.members {
            let gone: Vec<String> = old
                .members
                .iter()
                .filter(|n| !new.members.contains(n))
                .map(|&n| self.name_of(n, named))
                .collect::<Result<_, _>>()?;
            let is_gone = |m: &Node| gone.contains(&m.text().into_owned());
            let come: Vec<u32> = new
                .members
                .iter()
                .copied()
                .filter(|n| !old.members.contains(n))
                .collect();
            if come.is_empty() {
                members(node).filter(is_gone).try_for_each(|word| f.remove(word))?;
            } else {
                // What the board does not hold stays in the list.
                let stay = members(node).filter(|m| !is_gone(m));
                let mut words: Vec<String> = stay.map(|m| String::from_utf8_lossy(m.raw()).into()).collect();
                for n in come {
                    words.push(self.group_name(&self.name_of(n, named)?));
                }
                let list = node.get("members").ok_or(UNSAVED)?;
                f.replace(list, &format!("(members {})", words.join(" ")))?;
            }
        }
        let Some(motion) = motion else { return Ok(()) };
        for list in node.args().filter(|n| n.is_list() && n.head() != b"members") {
            move_points(f, list, &motion)?;
        }
        match node.get("layer") {
            Some(layer) if motion.over => self.names.turn_over(f, layer),
            _ => Ok(()),
        }
    }

    fn fresh_group(&self, group: &Group, src: u32, named: &Named) -> Result<String, Error> {
        let names: Vec<String> = group
            .members
            .iter()
            .map(|&n| Ok(self.group_name(&self.name_of(n, named)?)))
            .collect::<Result<_, Error>>()?;
        let lock = if group.locked {
            self.names.flag_text("locked")
        } else {
            String::new()
        };
        let id = if self.names.has_quoted_uuids() { "uuid" } else { "id" };
        let id = format!("({id} {})", self.group_name(&self.uuids.make(src, 0)));
        // KiCad reads the name of a generator first, and then what it keeps, in any order.
        if let Some(kept) = &group.generated {
            let name = quote(&group.name);
            return Ok(format!(
                "(generated {id} (name {name}) {kept} (members {}))",
                names.join(" ")
            ));
        }
        // A single word can only stand before the lists.
        let head = if lock.starts_with('(') {
            format!("{id} {lock}")
        } else {
            format!("{lock} {id}")
        };
        Ok(format!(
            "(group {} {head} (members {}))",
            quote(&group.name),
            names.join(" ")
        ))
    }

    fn group_name(&self, uuid: &str) -> String {
        if self.names.has_quoted_uuids() {
            quote(uuid)
        } else {
            uuid.to_owned()
        }
    }

    /// What a member is called in the file as it will be.
    fn name_of(&self, src: u32, named: &Named) -> Result<String, Error> {
        if let Some(name) = named.new.get(&src) {
            return Ok(name.clone());
        }
        let given = || self.uuids.make(src, 0);
        if src >= MADE {
            return Ok(given());
        }
        Ok(name(self.node(src)?).unwrap_or_else(given))
    }
}

fn by_number(board: &Board) -> HashMap<u32, &Group> {
    board.groups.iter().filter_map(|g| Some((g.src?, g))).collect()
}

/// The points that say where something is, which go along when it is moved.
fn places(thing: &Thing) -> Vec<Point> {
    let tracks = thing.tracks.iter().flat_map(|t| match t.shape {
        TrackShape::Line { start, end } => vec![start, end],
        TrackShape::Arc(arc) => vec![arc.start, arc.mid, arc.end],
    });
    let vias = thing.vias.iter().map(|v| v.at);
    let shapes = thing.shapes.iter().flat_map(|s| points_of(s));
    tracks.chain(vias).chain(shapes).collect()
}
