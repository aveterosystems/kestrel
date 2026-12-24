//! Parts, with everything in them.

use ecad_model::*;

use super::fragment::Fragment;
use super::motion::Motion;
use super::thing::Things;
use super::{UNSAVED, Writer};
use crate::{Error, Node, quote};

/// How the part moved that something is in, and where it is now.
pub(super) struct Moved {
    pub motion: Motion,
    pub place: Placement,
}

impl Writer<'_> {
    pub fn part(&self, f: &mut Fragment, node: Node, old: &Footprint, new: &Footprint) -> Result<(), Error> {
        check(old, new)?;
        if old.place != new.place {
            let at = node.get("at").ok_or(UNSAVED)?;
            f.point(at, new.place.at)?;
            if old.place.angle != new.place.angle {
                f.angle(at, new.place.angle)?;
            }
        }
        if old.side != new.side {
            self.names.turn_over(f, node.get("layer").ok_or(UNSAVED)?)?;
        }
        if old.locked != new.locked {
            self.names.flag(f, node, "locked", new.locked)?;
        }
        undrawn_properties(f, node, old, new)?;
        self.insides(f, node, old, new)
    }

    fn insides(&self, f: &mut Fragment, node: Node, old: &Footprint, new: &Footprint) -> Result<(), Error> {
        let moved = Moved {
            motion: Motion::of_part(old, new),
            place: new.place,
        };
        let (before, after) = (Things::inside(old, self.old), Things::inside(new, self.new));
        if before.by_src.len() != after.by_src.len() || !after.unnumbered.is_empty() {
            return Err(UNSAVED);
        }
        let still = moved.motion.is_none();
        for child in node.args().filter(|n| n.is_list()) {
            match (before.by_src.get(&child.id()), after.by_src.get(&child.id())) {
                (Some(old), Some(new)) if still && old == new => {}
                // Some things in a part say where they are on the board, so they change when it moves.
                (Some(old), Some(new)) => self.change(f, child, old, new, Some(&moved))?,
                (None, None) if !still => self.loose(f, child, &moved.motion)?,
                (None, None) => {}
                _ => return Err(UNSAVED),
            }
        }
        Ok(())
    }
}

/// Refuses what cannot be saved yet, so that it is not lost without a word.
fn check(old: &Footprint, new: &Footprint) -> Result<(), Error> {
    let names = |f: &Footprint| {
        f.properties
            .iter()
            .map(|p| (p.name.clone(), p.text.is_some()))
            .collect::<Vec<_>>()
    };
    let same = old.library == new.library
        && old.description == new.description
        && old.path == new.path
        && old.flags == new.flags
        && old.models == new.models
        && old.net_ties == new.net_ties
        && old.clearance == new.clearance
        // A copy has none until it is saved.
        && (old.uuid == new.uuid || new.uuid.is_empty())
        && names(old) == names(new);
    if same { Ok(()) } else { Err(UNSAVED) }
}

/// Changes what the properties say that are not drawn. The others are texts like any other.
fn undrawn_properties(f: &mut Fragment, node: Node, old: &Footprint, new: &Footprint) -> Result<(), Error> {
    for (old, new) in old.properties.iter().zip(&new.properties) {
        if new.text.is_some() || old.value == new.value {
            continue;
        }
        let word = value_of(node, &new.name).ok_or(UNSAVED)?;
        f.replace(word, &quote(&new.value))?;
    }
    Ok(())
}

/// Where a part gives the value of a property that is not drawn.
fn value_of<'a>(part: Node<'a>, name: &str) -> Option<Node<'a>> {
    let lower = name.to_lowercase();
    let property = part
        .all("property")
        .filter(|n| n.arg(0).is_some_and(|word| word.text() == name));
    // KiCad 7 and older have the reference and value as texts, which may be on a layer the board lacks.
    let text = part
        .all("fp_text")
        .filter(|n| n.arg(0).is_some_and(|word| word.text() == lower));
    let words = |n: Node<'a>| n.args().filter(|w| !w.is_list() && w.raw() != b"locked").nth(1);
    let found = property.last().or(text.last()).and_then(words);
    found.or_else(|| part.get(&lower)?.arg(0))
}
