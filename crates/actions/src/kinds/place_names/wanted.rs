//! Every marking of the board: what the design says, what somebody made of it, and the texts it has on the board now.

use std::collections::BTreeSet;

use ecad_edit::{Groups, Item};
use ecad_model::{Board, Point, Rect, Schematic};
use ecad_needs::{Identity, Marking, MarkingAbout, MarkingKind, markings};

use super::{Lettering, TextKind, asked::checked};
use crate::loads::loads_of;

/// A marking and what it is to say.
#[derive(Clone, Debug)]
pub(super) struct Entry {
    /// With the words from the design, or none if only somebody asked for it.
    pub marking: Marking,
    /// The words it gets.
    pub says: String,
    /// Its texts on the board, on the side it is read from first and the other one.
    pub now: [Option<u32>; 2],
}

pub(super) struct Wanted {
    /// Those that were asked for, and that aren't locked.
    pub entries: Vec<Entry>,
    /// The lists of pins that stand for rows without room, in the same way.
    pub lists: Vec<Entry>,
    /// Texts of ours about something that is gone.
    gone: Vec<u32>,
    /// The parts that nothing says the purpose of.
    pub unknown: Vec<usize>,
    /// The same, whether that was asked for or not.
    nameless: Vec<usize>,
}

/// A text of ours on the board.
struct Own {
    text: u32,
    identity: Identity,
}

impl Wanted {
    pub fn new(board: &Board, schematic: &Schematic, asked: &Lettering) -> Result<Self, String> {
        let found = markings(board, schematic, &loads_of(board));
        let own = own_texts(board);
        let given: Vec<(Marking, &String)> = asked
            .texts
            .iter()
            .map(|(name, words)| Ok((checked(board, name, words)?, words)))
            .collect::<Result<_, String>>()?;
        let given_words = |marking: &Marking| given.iter().find(|(new, _)| is_same_subject(marking, new));
        let mut all = found.all;
        all.extend(only_on_board(board, &all, &own));
        for (new, _) in &given {
            if !all.iter().any(|marking| is_same_subject(marking, new)) {
                all.push(new.clone());
            }
        }
        let with_texts = |marking| entry(board, marking, &own);
        let mut lists: Vec<Entry> = lists(board, &all).into_iter().map(with_texts).collect();
        let mut entries: Vec<Entry> = all.into_iter().map(with_texts).collect();
        let gone = gone(board, &own, entries.iter().chain(&lists));
        for entry in &mut entries {
            if let Some((_, words)) = given_words(&entry.marking) {
                entry.says = (*words).clone();
            }
        }
        let is_locked = locked_parts(board, &entries, &lists);
        entries.retain(|entry| given_words(&entry.marking).is_some() || asked.is_about(&entry.marking));
        entries.retain(|entry| !is_locked(entry));
        lists.retain(|list| entries.iter().any(|entry| entry.is_pin_of(list)) && !is_locked(list));
        let has_words = |part: usize| {
            let mut its = entries.iter().filter(|entry| entry.marking.part() == Some(part));
            its.any(|entry| entry.marking.kind == MarkingKind::Function && !entry.says.is_empty())
        };
        let is_asked = |part: &usize| asked.is_about_part(*part as u32) && asked.kinds.contains(&TextKind::Functions);
        let nameless = found.unknown.clone();
        let unknown = found.unknown.into_iter().filter(is_asked);
        let unknown = unknown.filter(|part| !has_words(*part)).collect();
        Ok(Self {
            entries,
            lists,
            gone,
            unknown,
            nameless,
        })
    }

    /// Whether a connector gets a list of its pins where there is no room at them. One with a name does without.
    pub fn is_listed(&self, list: &Entry) -> bool {
        list.now.iter().any(Option::is_some) || list.marking.part().is_some_and(|part| self.nameless.contains(&part))
    }

    /// The texts on the board that make way for new ones.
    pub fn replaced(&self, asked: &Lettering) -> Vec<u32> {
        let own = self
            .entries
            .iter()
            .chain(&self.lists)
            .flat_map(|entry| entry.now)
            .flatten();
        let gone = self.gone.iter().copied().filter(|_| asked.parts.is_none());
        own.chain(gone).collect::<BTreeSet<_>>().into_iter().collect()
    }
}

impl Entry {
    /// Whether it is about one of the pins of a list.
    pub fn is_pin_of(&self, list: &Self) -> bool {
        self.marking.kind == MarkingKind::Pin && self.marking.part() == list.marking.part()
    }

    pub fn is_corrected(&self) -> bool {
        self.says != self.marking.words
    }
}

impl Lettering {
    fn is_about(&self, marking: &Marking) -> bool {
        let is_part = match marking.part() {
            Some(part) => self.is_about_part(part as u32),
            None => self.parts.is_none(),
        };
        is_part && self.kinds.contains(&TextKind::of(marking.kind))
    }

    pub(super) fn is_about_part(&self, part: u32) -> bool {
        self.parts.as_ref().is_none_or(|parts| parts.contains(&part))
    }
}

/// Whether two are about the same thing. A part has one mark.
fn is_same_subject(one: &Marking, other: &Marking) -> bool {
    let is_mark = one.kind == MarkingKind::Mark && one.part() == other.part();
    one.kind == other.kind && (is_mark || one.about == other.about)
}

fn own_texts(board: &Board) -> Vec<Own> {
    let own = |(text, at): (u32, &ecad_model::Text)| {
        let uuid = board.markings.get(&at.src?)?;
        Some(Own {
            text,
            identity: Identity::from_uuid(*uuid),
        })
    };
    (0..).zip(board.texts.iter()).filter_map(own).collect()
}

/// Texts of ours that no marking has any more. What somebody wrote themselves stays.
fn gone<'a>(board: &Board, own: &[Own], entries: impl Iterator<Item = &'a Entry>) -> Vec<u32> {
    let known: BTreeSet<u32> = entries.flat_map(|entry| entry.now).flatten().collect();
    let is_gone =
        |own: &&Own| !known.contains(&own.text) && !own.identity.is_corrected(&board.texts[own.text as usize].text);
    own.iter().filter(is_gone).map(|own| own.text).collect()
}

/// Markings that the design doesn't give and that somebody asked for before, as the board has their texts.
fn only_on_board(board: &Board, known: &[Marking], own: &[Own]) -> Vec<Marking> {
    let is_own = |marking: &Marking| {
        let is_known = |other: &Marking| is_same_subject(other, marking);
        let identities = [false, true].map(|is_far| Identity::of(marking, board, is_far));
        let its = |own: &&Own| identities.iter().any(|identity| identity.is_about(&own.identity));
        let is_corrected = |own: &Own| own.identity.is_corrected(&board.texts[own.text as usize].text);
        !known.iter().any(is_known) && own.iter().find(its).is_some_and(is_corrected)
    };
    if own.is_empty() {
        return Vec::new();
    }
    let marking = |kind, about| Marking {
        kind,
        about,
        words: String::new(),
    };
    let of_part = |part: usize| {
        let pins = board.footprints[part]
            .pads
            .iter()
            .map(move |pad| MarkingAbout::Pin(part, pad.number.clone()));
        let pins =
            pins.flat_map(move |pin| [MarkingKind::Pin, MarkingKind::Mark].map(|kind| marking(kind, pin.clone())));
        let kinds = [MarkingKind::Function, MarkingKind::Warning];
        kinds
            .map(|kind| marking(kind, MarkingAbout::Part(part)))
            .into_iter()
            .chain(pins)
    };
    let all = (0..board.footprints.len()).flat_map(of_part);
    let mut all: Vec<Marking> = all
        .chain([marking(MarkingKind::Title, MarkingAbout::Board)])
        .filter(is_own)
        .collect();
    // Several pads can have one number.
    all.dedup();
    all
}

/// The lists that rows of pins become where there is no room for them, one for each part.
fn lists(board: &Board, all: &[Marking]) -> Vec<Marking> {
    let is_pin = |marking: &&Marking| marking.kind == MarkingKind::Pin;
    let parts: BTreeSet<usize> = all.iter().filter(is_pin).filter_map(Marking::part).collect();
    let list = |part: usize| {
        let its = all.iter().filter(is_pin).filter(|marking| marking.part() == Some(part));
        Marking {
            kind: MarkingKind::Pin,
            about: MarkingAbout::Part(part),
            words: listed(board, its.map(|marking| (marking, &*marking.words))),
        }
    };
    parts.into_iter().map(list).collect()
}

/// The numbers of pins with what is on each, one below the other as the pins are, or from left to right.
pub(super) fn listed<'a>(board: &Board, pins: impl Iterator<Item = (&'a Marking, &'a str)>) -> String {
    let line = |(marking, words): (&Marking, &str)| {
        let MarkingAbout::Pin(part, pin) = &marking.about else {
            return None;
        };
        let part = &board.footprints[*part];
        let pad = part.pads.iter().find(|pad| pad.number == *pin)?;
        Some((part.place.apply(pad.at), format!("{pin} {words}")))
    };
    let mut lines: Vec<(Point, String)> = pins.filter_map(line).collect();
    let around = Rect::around(lines.iter().map(|(at, _)| *at));
    let is_level = !lines.is_empty() && around.max.x - around.min.x > around.max.y - around.min.y;
    lines.sort_by_key(|(at, _)| if is_level { (at.x, at.y) } else { (at.y, at.x) });
    lines.into_iter().map(|(_, line)| line).collect::<Vec<_>>().join("\n")
}

/// A marking with its texts on the board. What somebody made of the words stays.
fn entry(board: &Board, marking: Marking, own: &[Own]) -> Entry {
    let now = [false, true].map(|is_far| {
        let identity = Identity::of(&marking, board, is_far);
        own.iter().find(|own| own.identity.is_about(&identity))
    });
    let corrected = now.iter().flatten().find_map(|own| {
        let text = &board.texts[own.text as usize].text;
        own.identity.is_corrected(text).then(|| text.to_string())
    });
    Entry {
        says: corrected.unwrap_or_else(|| marking.words.clone()),
        marking,
        now: now.map(|own| own.map(|own| own.text)),
    }
}

/// Whether a marking has a locked text, or another pin of its connector has.
fn locked_parts(board: &Board, entries: &[Entry], lists: &[Entry]) -> impl Fn(&Entry) -> bool + use<> {
    let groups = Groups::on(board);
    let is_locked = |entry: &&Entry| {
        entry
            .now
            .iter()
            .flatten()
            .any(|&text| groups.is_locked(Item::Text(text)))
    };
    // The pins of a connector keep in line, so one that stays holds the others.
    let key = |marking: &Marking| (marking.kind, marking.part());
    let locked: Vec<_> = entries
        .iter()
        .chain(lists)
        .filter(is_locked)
        .map(|entry| key(&entry.marking))
        .collect();
    move |entry| locked.contains(&key(&entry.marking))
}
