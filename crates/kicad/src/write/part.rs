//! Parts, with everything in them.

use ecad_model::*;

use super::fragment::Fragment;
use super::fresh_part::model;
use super::motion::Motion;
use super::thing::Things;
use super::{UNSAVED, Writer};
use crate::{Error, Node, quote};

/// What stands before the path in a part.
const BEFORE_PATH: [&str; 8] = ["layer", "uuid", "tstamp", "at", "descr", "tags", "property", "fp_text"];

/// How the part moved that something is in, and where it is now.
pub(super) struct Moved {
    pub motion: Motion,
    pub place: Placement,
}

impl Writer<'_> {
    pub fn part(&self, f: &mut Fragment, node: Node, old: &Footprint, new: &Footprint) -> Result<(), Error> {
        check(old, new)?;
        self.part_variants(f, node, old, new)?;
        if old.place != new.place {
            let at = node.get("at").ok_or(UNSAVED)?;
            f.point(at, new.place.at)?;
            if old.place.angle != new.place.angle {
                f.angle(at, new.place.angle)?;
            }
        }
        if old.side != new.side {
            self.names.turn_over(f, node.all("layer").last().ok_or(UNSAVED)?)?;
        }
        if old.private.layers != new.private.layers {
            self.names.turn_over(f, node.get("private_layers").ok_or(UNSAVED)?)?;
        }
        if old.locked != new.locked {
            self.names.flag(f, node, "locked", new.locked)?;
        }
        if old.path != new.path {
            f.word(node, "path", &BEFORE_PATH, new.path.as_deref())?;
        }
        if old.description != new.description {
            f.word(node, "descr", &BEFORE_PATH[..4], new.description.as_deref())?;
        }
        if old.library != new.library {
            f.replace(node.arg(0).ok_or(UNSAVED)?, &quote(&new.library))?;
        }
        change_models(f, node, &old.models, &new.models)?;
        change_marks(f, node, &old.flags, &new.flags)?;
        if new.properties.len() == old.properties.len() {
            undrawn_properties(f, node, old, new)?;
            return self.insides(f, node, old, new);
        }
        // Fields that came after it was read.
        let mut kept = new.clone();
        let added = kept.properties.split_off(old.properties.len());
        undrawn_properties(f, node, old, &kept)?;
        self.insides(f, node, old, &kept)?;
        added
            .iter()
            .try_for_each(|p| f.insert(node, &BEFORE_PATH[..7], &self.fresh_property(p, new)))
    }

    /// A property that is nowhere in a file yet.
    pub fn fresh_property(&self, p: &Property, part: &Footprint) -> String {
        let start = format!("property {} {}", quote(&p.name), quote(&p.value));
        // Before KiCad 8 no property was drawn.
        let drawn = p.text.as_ref().filter(|_| self.names.version >= 20230620);
        let Some(text) = drawn else {
            return format!("({start})");
        };
        let mut name = || self.names.uuid(&self.uuids.make(text.src.unwrap_or(0), 0));
        self.fresh_text(text, &start, "", &mut name, Some(&part.place))
    }

    fn insides(&self, f: &mut Fragment, node: Node, old: &Footprint, new: &Footprint) -> Result<(), Error> {
        let moved = Moved {
            motion: Motion::of_part(old, new),
            place: new.place,
        };
        let before = Things::inside(old, self.old, |src| self.old.origin(src));
        let after = Things::inside(new, self.new, |src| match self.places.get(&src?) {
            Some(&place) => Some(place),
            None => self.new.origin(src),
        });
        let only_kept = after.by_src.keys().all(|src| before.by_src.contains_key(src));
        let same_count = before.by_src.len() == after.by_src.len() && after.unnumbered.is_empty();
        if !only_kept || !(same_count || self.in_library) {
            return Err(UNSAVED);
        }
        let still = moved.motion.is_none();
        for child in node.args().filter(|n| n.is_list()) {
            match (before.by_src.get(&child.id()), after.by_src.get(&child.id())) {
                (Some(old), Some(new)) if still && old == new => {}
                // Some things in a part say where they are on the board, so they change when it moves.
                (Some(old), Some(new)) => self.change(f, child, old, new, Some(&moved))?,
                (Some(_), None) => f.remove(child)?,
                (None, None) if !still => self.loose(f, child, &moved.motion)?,
                (None, None) => {}
                (None, Some(_)) => return Err(UNSAVED),
            }
        }
        after
            .unnumbered
            .iter()
            .try_for_each(|thing| self.add_inside(f, node, thing, new))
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
    let same = old.net_ties == new.net_ties
        && old.joined_pads == new.joined_pads
        && old.same_numbers_join == new.same_numbers_join
        && (old.clearance, old.pad_join) == (new.clearance, new.pad_join)
        // A copy has none until it is saved.
        && (old.uuid == new.uuid || new.uuid.is_empty())
        && names(new).starts_with(&names(old));
    if same { Ok(()) } else { Err(UNSAVED) }
}

/// Writes the 3D models that changed, and leaves the others as they are written.
fn change_models(f: &mut Fragment, node: Node, old: &[Model3d], new: &[Model3d]) -> Result<(), Error> {
    if old == new {
        return Ok(());
    }
    let written: Vec<Node> = node.all("model").collect();
    if written.len() != old.len() {
        return Err(UNSAVED);
    }
    for ((node, old), new) in written.iter().zip(old).zip(new) {
        if old != new {
            f.replace(*node, &model(new))?;
        }
    }
    for node in written.iter().skip(new.len()) {
        f.remove(*node)?;
    }
    let last = node.children().last();
    for model in new.iter().skip(old.len()).map(model) {
        f.insert_after(node, last, &model)?;
    }
    Ok(())
}

/// Changes the words that say which lists leave a part out, and lets others be.
fn change_marks(f: &mut Fragment, node: Node, old: &FootprintFlags, new: &FootprintFlags) -> Result<(), Error> {
    if old == new {
        return Ok(());
    }
    let mut words: Vec<String> = Vec::new();
    let list = node.get("attr");
    let known = flag_words(new);
    let says = |word: &str| known.iter().find(|(_, name)| *name == word);
    for word in list.into_iter().flat_map(Node::args).map(|w| w.text().into_owned()) {
        // An old word for two of the others.
        if word != "virtual" && says(&word).is_none_or(|(on, _)| *on) {
            words.push(word);
        }
    }
    for (_, name) in known.iter().filter(|(on, _)| *on) {
        if !words.iter().any(|w| w == name) {
            words.push((*name).to_owned());
        }
    }
    let text = format!("(attr {})", words.join(" "));
    match list {
        Some(list) if words.is_empty() => f.remove(list),
        Some(list) => f.replace(list, &text),
        None if words.is_empty() => Ok(()),
        None => {
            let after = ["path", "sheetname", "sheetfile", "units", "clearance", "zone_connect"];
            f.insert(node, &[&BEFORE_PATH[..], &after].concat(), &text)
        }
    }
}

/// The words of a file for what a part is, and whether they hold.
pub(super) fn flag_words(flags: &FootprintFlags) -> [(bool, &'static str); 6] {
    [
        (flags.smd, "smd"),
        (flags.through_hole, "through_hole"),
        (flags.board_only, "board_only"),
        (flags.not_in_positions, "exclude_from_pos_files"),
        (flags.not_in_bom, "exclude_from_bom"),
        (flags.do_not_fit, "dnp"),
    ]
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
