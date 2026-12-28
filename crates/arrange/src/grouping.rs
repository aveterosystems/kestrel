//! Which patches go together on the sheet: those of a group under its title, and each with the
//! texts that belong to its parts.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_model::{Point, Rect, SchText};
use ecad_nets::Page;

use crate::circuit::{Group, Note, Origin, Reading};
use crate::layout::{Spot, body_rooms};
use crate::panels;
use crate::patch::{Patch, Words};
use crate::squares::{Area, Cell};
use crate::symbols::extent;
use crate::ties;
use crate::writing::title;

/// How far a note keeps from everything.
const AIR: i32 = 1;

/// The block of parts that have none of their own, where all others have a frame.
const OTHER: &str = "Other parts";

/// What to write below the parts of a block that is so many squares wide: what is asked for, or else what was there. That
/// keeps its lines, as breaking them again would leave single words between them.
fn note_of(reading: &Reading, notes: &[(Arc<str>, Arc<str>)], name: &Arc<str>, wide: i32) -> Option<SchText> {
    let asked = notes.iter().rev().find(|note| note.0 == *name);
    let was = || {
        let panel = reading.old_panels.iter().find(|panel| panel.name == *name)?;
        Some(panels::note(&panel.note.as_ref()?.1, i32::MAX / 2))
    };
    let note = asked.map(|note| panels::note(&note.1, wide)).or_else(was);
    note.filter(|note| !note.text.is_empty())
}

/// Patches that go wherever there is room, each with where that has to be. `page` is the sheet without what is drawn
/// again, and `notes` are those that are asked for, by the names of their groups.
pub(crate) fn by_group(
    reading: &Reading,
    page: &Page,
    notes: &[(Arc<str>, Arc<str>)],
    mut patches: Vec<Patch>,
) -> Vec<(Patch, Spot)> {
    add_notes(reading, page, &mut patches);
    let mut order: Vec<(Option<Group>, usize)> = Vec::new();
    let mut groups: BTreeMap<(Option<Group>, usize), Vec<Patch>> = BTreeMap::new();
    for patch in patches {
        let mut pieces = patch.symbols.iter().map(|s| &reading.circuit.pieces[s.piece]);
        let first = pieces.clone().find(|piece| !piece.is_sign()).or_else(|| pieces.next());
        let group = first.map_or((None, 0), |piece| (piece.group.clone(), piece.section));
        if !order.contains(&group) {
            order.push(group.clone());
        }
        groups.entry(group).or_default().push(patch);
    }
    let names: Vec<Arc<str>> = order
        .iter()
        .filter_map(|key| Some(key.0.as_ref()?.name.clone()))
        .collect();
    let mut all = Vec::new();
    for key in order {
        let patches = groups.remove(&key).unwrap_or_default();
        let (group, section) = key;
        let there = |near| Spot {
            near,
            section,
            ..Spot::default()
        };
        // Every part of a sheet in frames has to be in one.
        let other = || Group {
            name: OTHER.into(),
            title: None,
        };
        let group = group.or_else(|| reading.settling.is_some().then(other));
        let Some(group) = group else {
            let (alone, patches) = lonely(reading, patches);
            all.extend(
                patches
                    .into_iter()
                    .map(|patch| (there(old_place(reading, page, &patch)), patch)),
            );
            all.extend((!alone.is_empty()).then(|| (there(None), packed(alone))));
            continue;
        };
        let near = reading.standing.get(&group.name).filter(|_| group.title.is_none());
        if near.is_some() && reading.settling.is_some() {
            let spot = Spot {
                into: Some(group.name),
                ..there(None)
            };
            all.push((spot, packed(patches)));
            continue;
        }
        if near.is_some() {
            all.extend(patches.into_iter().map(|patch| (there(near.copied()), patch)));
            continue;
        }
        let name = group.name.clone();
        let (title, words) = match group.title {
            Some(n) => (page.sheet().texts[n].clone(), Words::Old(n)),
            None => (title(&group.name, Point::ZERO), Words::Title(group.name)),
        };
        let is_framed = reading.kept.is_none() || reading.settling.is_some();
        let patch = if is_framed {
            in_a_frame(title, words, |wide| note_of(reading, notes, &name, wide), patches)
        } else {
            under_title(title, words, patches)
        };
        all.push((there(old_place(reading, page, &patch)), patch));
    }
    let into = names.into_iter().next().filter(|_| reading.settling.is_some());
    let ties = ties::patches(&reading.circuit).into_iter().map(|(section, patch)| {
        let spot = Spot {
            section,
            into: into.clone(),
            ..Spot::default()
        };
        (spot, patch)
    });
    all.extend(ties);
    all.into_iter().map(|(spot, patch)| (patch, spot)).collect()
}

/// Those that nothing is joined to, such as mounting holes, which stand together, and the others. Where parts go back to
/// their places none has to.
fn lonely(reading: &Reading, patches: Vec<Patch>) -> (Vec<Patch>, Vec<Patch>) {
    let is_joined = |patch: &Patch| {
        let mut pins = patch.symbols.iter().flat_map(|s| &reading.circuit.pieces[s.piece].pins);
        pins.any(|pin| pin.net.is_some())
    };
    patches
        .into_iter()
        .partition(|patch| !reading.goes_back && !is_joined(patch))
}

/// Where the parts of a patch were, if they go back there.
fn old_place(reading: &Reading, page: &Page, patch: &Patch) -> Option<Area> {
    let old = patch
        .symbols
        .iter()
        .filter_map(|s| match reading.circuit.pieces[s.piece].origin {
            Origin::Again(n) => page.sheet().symbols.get(n),
            Origin::New(_) => None,
        });
    let bodies = old
        .filter(|_| reading.goes_back)
        .flat_map(|symbol| body_rooms(page, symbol));
    let room = bodies.fold(Rect::EMPTY, Rect::union);
    (!room.is_empty()).then(|| Area::under(room))
}

/// Puts texts above or below their parts, as near as there is room on the patch.
fn add_notes(reading: &Reading, page: &Page, patches: &mut [Patch]) {
    let sheet = page.sheet();
    // Where the part of a note is now, and where it was.
    let part_of = |note: &Note, patch: &Patch| {
        patch
            .symbols
            .iter()
            .find_map(|s| match reading.circuit.pieces[s.piece].origin {
                Origin::Again(n) if sheet.symbols[n].uuid == note.part => Some((s.at, sheet.symbols[n].place.at)),
                _ => None,
            })
    };
    let rooms = reading.notes.iter().map(|note| {
        let texts = note.texts.iter().map(|&n| &sheet.texts[n]);
        let rooms = texts.map(|text| extent(&text.text, text.at, text.angle, &text.style));
        (note, rooms.fold(Rect::EMPTY, Rect::union))
    });
    let mut notes: Vec<(&Note, Rect)> = rooms.collect();
    // From the parts outwards, so that they keep their order.
    notes.sort_by_key(|(note, room)| if note.is_above { -room.max.y } else { room.min.y });
    for (note, room) in notes {
        let found = patches
            .iter_mut()
            .find_map(|patch| part_of(note, patch).map(|part| (patch, part)));
        let Some((patch, (now, was))) = found else { continue };
        let there = |rows: i32| {
            let edge = if note.is_above { room.max.y } else { room.min.y };
            let by = Point::new(now.point().x - was.x, Cell::new(0, rows).point().y - edge);
            let moved = Rect {
                min: room.min + by,
                max: room.max + by,
            };
            (Area::under(moved), by)
        };
        let taken: Vec<Area> = patch.rooms().map(|room| room.grown(AIR)).collect();
        let is_free = |at: &(Area, Point)| !taken.iter().any(|room| room.meets(&at.0));
        let way = if note.is_above { -1 } else { 1 };
        let Some((area, by)) = (0..).map(|n| there(now.y + way * n)).find(is_free) else {
            continue;
        };
        patch.solid.push(area);
        let texts = note.texts.iter().map(|&n| (Words::Old(n), sheet.texts[n].at + by));
        patch.texts.extend(texts);
    }
}

/// Sets patches in rows that make a shape a little wider than high.
fn packed(patches: Vec<Patch>) -> Patch {
    const APART: i32 = 4;
    let areas: Vec<Area> = patches.iter().map(Patch::area).collect();
    let room: i32 = areas.iter().map(|a| (a.size().x + APART) * (a.size().y + APART)).sum();
    let widest = areas.iter().map(|a| a.size().x).max().unwrap_or(0);
    let width = widest.max((f64::from(room) * 1.6).sqrt() as i32);
    let mut whole = Patch::default();
    let (mut corner, mut high) = (Cell::default(), 0);
    for (patch, area) in std::iter::zip(patches, areas) {
        let size = area.size();
        if corner.x > 0 && corner.x + size.x > width {
            corner = Cell::new(0, corner.y + high + APART);
            high = 0;
        }
        whole.add(patch.moved(corner - area.min));
        corner.x += size.x + APART;
        high = high.max(size.y);
    }
    whole
}

/// Patches of a group in a frame with its name and its notes.
fn in_a_frame(title: SchText, words: Words, note: impl FnOnce(i32) -> Option<SchText>, patches: Vec<Patch>) -> Patch {
    let mut whole = packed(patches);
    let content = whole.area();
    let note = note(content.size().x);
    let (frame, title_at, note_at) = panels::around(content, &title, note.as_ref());
    whole.texts.push((words, title_at));
    whole.texts.extend(note.map(|note| (Words::Note(note.text), note_at)));
    whole.frames.push(frame);
    whole.solid.push(frame);
    whole
}

/// Patches of a group with its name above them.
fn under_title(title: SchText, words: Words, patches: Vec<Patch>) -> Patch {
    let mut whole = packed(patches);
    let at = Cell::new(0, -3).point();
    let shown = extent(&title.text, title.at, title.angle, &title.style);
    let low = Point::new(shown.min.x, shown.max.y);
    let room = Rect {
        min: shown.min - low + at,
        max: shown.max - low + at,
    };
    // A little air around it, as it may stand right below the frame of the sheet.
    whole.solid.push(Area::under(room).grown(1));
    whole.texts.push((words, title.at - low + at));
    whole
}
