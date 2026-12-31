//! Markings as captions that want a place, and what comes back as texts that can be told from others.

use std::sync::Arc;

use ecad_model::{Board, Footprint, LayerId, LayerKind, Nm, PadKind, Side, Text};
use ecad_needs::{Identity, Marking, MarkingAbout, MarkingKind};
use ecad_place::{Caption, Says};

use super::wanted::{Entry, Wanted, listed};
use super::{Lettering, OnSide};

/// How tall letters at pins are, which is what KiCad's library convention F5.1 has for references.
pub(crate) const HEIGHT: Nm = 1_000_000;

/// A caption, and the markings it is made of.
pub(super) struct Planned<'a> {
    pub caption: Caption,
    /// One for each text.
    pub entries: Vec<&'a Entry>,
    /// What stands for all of them where there is only room for a list.
    list: Option<&'a Entry>,
    is_far: bool,
}

/// The captions for what has something to say.
pub(super) fn planned<'a>(board: &Board, wanted: &'a Wanted, asked: &Lettering) -> Vec<Planned<'a>> {
    let mut groups: Vec<(Vec<&Entry>, Option<&Entry>)> = Vec::new();
    for entry in wanted.entries.iter().filter(|entry| !entry.says.is_empty()) {
        let list = wanted.lists.iter().find(|list| entry.is_pin_of(list));
        let same = groups
            .iter_mut()
            .find(|(first, _)| list.is_some_and(|list| first[0].is_pin_of(list)));
        match same {
            Some((all, _)) => all.push(entry),
            None => groups.push((vec![entry], list)),
        }
    }
    let plan = |(entries, list): (Vec<&'a Entry>, Option<&'a Entry>)| {
        let sides = sides(board, entries[0], asked.side);
        let on = |(n, layers): (usize, Vec<LayerId>)| {
            let mut caption = caption(board, &entries, list, (n, layers), asked)?;
            if let Says::Pins { listed, titled, .. } = &mut caption.says
                && !list.is_some_and(|list| wanted.is_listed(list))
            {
                (*listed, *titled) = Default::default();
            }
            Some(Planned {
                caption,
                entries: entries.clone(),
                list,
                is_far: n > 0,
            })
        };
        sides.into_iter().enumerate().filter_map(on).collect::<Vec<_>>()
    };
    groups.into_iter().flat_map(plan).collect()
}

fn caption(
    board: &Board,
    entries: &[&Entry],
    list: Option<&Entry>,
    (side, layers): (usize, Vec<LayerId>),
    asked: &Lettering,
) -> Option<Caption> {
    let first = entries[0];
    let part = first.marking.part();
    let one = |entry: &Entry| vec![(entry.now[side], words(entry))];
    let (says, now) = match (first.marking.kind, list) {
        // Somebody wrote the list in another way, which a row can't show.
        (MarkingKind::Pin, Some(list)) if list.is_corrected() && !entries.iter().any(|e| e.is_corrected()) => {
            (Says::Words(words(list)), one(list))
        }
        (MarkingKind::Pin, Some(list)) => pins(board, entries, list, side),
        (MarkingKind::Mark, _) => (Says::Mark(pad(board, first)?, words(first)), one(first)),
        _ => (Says::Words(words(first)), one(first)),
    };
    let height = height(first.marking.kind, asked.height.unwrap_or(HEIGHT));
    let now = now
        .into_iter()
        .map(|(text, says)| as_it_is(board, text?, says))
        .collect::<Option<Vec<Text>>>();
    // Another height than it has was asked for.
    let is_kept = |now: &Vec<Text>| asked.height.is_none() || now.iter().all(|text| text.style.size.1 == height);
    let is_together = |now: &Vec<Text>| {
        now.iter()
            .all(|text| text.layer == now[0].layer && layers.contains(&text.layer))
    };
    Some(Caption {
        part: part.map(|part| part as u32),
        says,
        height,
        now: now.filter(is_kept).filter(is_together).unwrap_or_default(),
        layers,
    })
}

/// The words of a caption, each with the text of the board that says it now.
type Now = Vec<(Option<u32>, Arc<str>)>;

/// The pins of a connector in all the ways they can be written, and what is there now.
fn pins(board: &Board, entries: &[&Entry], list: &Entry, side: usize) -> (Says, Now) {
    let each = entries
        .iter()
        .filter_map(|entry| Some((pad(board, entry)?, words(entry))));
    let listed: Arc<str> = listed(board, entries.iter().map(|entry| (&entry.marking, &*entry.says))).into();
    let titled: Arc<str> = titled(board, entries[0], &listed).into();
    let is_titled = |text: u32| board.texts[text as usize].text.lines().count() > listed.lines().count();
    let now = match list.now[side] {
        Some(text) => vec![(Some(text), if is_titled(text) { &titled } else { &listed }.clone())],
        None => entries.iter().map(|entry| (entry.now[side], words(entry))).collect(),
    };
    let each = each.collect();
    (Says::Pins { each, listed, titled }, now)
}

fn words(entry: &Entry) -> Arc<str> {
    Arc::from(&*entry.says)
}

fn pad(board: &Board, entry: &Entry) -> Option<u32> {
    let MarkingAbout::Pin(part, pin) = &entry.marking.about else {
        return None;
    };
    let mut pads = board.footprints[*part].pads.iter();
    pads.position(|pad| pad.number == *pin).map(|pad| pad as u32)
}

/// A list of pins with the name of its part, as it can be far from it.
fn titled(board: &Board, entry: &Entry, listed: &str) -> String {
    let name = entry
        .marking
        .part()
        .map_or("", |part| board.footprints[part].reference());
    format!("{name}\n{listed}")
}

/// A text that is on the board, with the words it gets.
fn as_it_is(board: &Board, text: u32, says: Arc<str>) -> Option<Text> {
    let text = board.texts.get(text as usize).filter(|text| text.visible)?;
    let outlines = text.outlines.clone().filter(|_| text.text == says);
    Some(Text {
        text: says,
        outlines,
        src: None,
        ..text.clone()
    })
}

/// What a connector and a button are for is read from further away than a pin, and the name of the board first.
fn height(kind: MarkingKind, at_pins: Nm) -> Nm {
    match kind {
        MarkingKind::Pin | MarkingKind::Mark => at_pins,
        MarkingKind::Function | MarkingKind::Warning => at_pins * 6 / 5,
        MarkingKind::Title => at_pins * 3 / 2,
    }
}

/// The silkscreens for a marking, the best first. Two lists are for one that is read from both sides.
fn sides(board: &Board, entry: &Entry, side: OnSide) -> Vec<Vec<LayerId>> {
    let silk = |side: Side| {
        let found = board
            .layers
            .iter()
            .position(|layer| layer.kind == LayerKind::Silk && layer.side == side);
        found.map(|layer| LayerId(layer as u8))
    };
    let part = entry.marking.part().map(|part| &board.footprints[part]);
    let is_below = part.is_some_and(|part| part.side == Side::Bottom);
    let (own, other) = if is_below {
        (Side::Bottom, Side::Top)
    } else {
        (Side::Top, Side::Bottom)
    };
    let goes_through = part.is_none_or(|part| is_through(part));
    let (own, other) = (silk(own), silk(other).filter(|_| goes_through));
    let sides = match (side, other) {
        (OnSide::Part, _) => vec![vec![own, other]],
        (OnSide::Other, Some(_)) => vec![vec![other]],
        (OnSide::Both, Some(_)) => vec![vec![own], vec![other]],
        (_, None) => vec![vec![own]],
    };
    let sides = sides
        .into_iter()
        .map(|layers| layers.into_iter().flatten().collect::<Vec<_>>());
    sides.filter(|layers| !layers.is_empty()).collect()
}

fn is_through(part: &Footprint) -> bool {
    part.pads.iter().any(|pad| pad.kind == PadKind::Through)
}

/// The texts that came out, each with a uuid that says what it is about.
pub(super) fn texts(board: &Board, planned: &[Planned], placed: &[Vec<Text>]) -> Vec<(Text, u128)> {
    let mut all = Vec::new();
    for (plan, texts) in planned.iter().zip(placed) {
        let uuid = |marking: &Marking| Identity::of(marking, board, plan.is_far).uuid();
        let is_listed = texts.len() == 1 && *texts[0].text != *plan.entries[0].says;
        if let Some(list) = plan.list.filter(|_| is_listed) {
            let mut marking = list.marking.clone();
            if texts[0].text.lines().count() > marking.words.lines().count() {
                marking.words = titled(board, list, &marking.words);
            }
            all.push((texts[0].clone(), uuid(&marking)));
        } else {
            all.extend(
                texts
                    .iter()
                    .cloned()
                    .zip(plan.entries.iter().map(|entry| uuid(&entry.marking))),
            );
        }
    }
    all
}

/// Whether a text of the board is what a new one would be.
pub(super) fn is_there(board: &Board, text: u32, (new, uuid): &(Text, u128)) -> bool {
    let old = &board.texts[text as usize];
    let is_its = old.src.is_some_and(|src| board.markings.get(&src) == Some(uuid));
    is_its
        && Text {
            src: old.src,
            ..new.clone()
        } == *old
}
