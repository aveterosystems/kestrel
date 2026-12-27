//! Which patches go together on the sheet: those of a group under its title, and each with the
//! texts that belong to its parts.

use std::collections::BTreeMap;

use ecad_model::{Point, Rect, SchText};
use ecad_nets::Page;

use crate::circuit::{Group, Note, Origin, Reading};
use crate::layout::{Spot, body_rooms};
use crate::patch::{Patch, Words};
use crate::squares::{Area, Cell};
use crate::symbols::extent;
use crate::ties;
use crate::writing::title;

/// Patches that go wherever there is room, each with where that has to be. `page` is the sheet without what is drawn
/// again.
pub(crate) fn by_group(reading: &Reading, page: &Page, mut patches: Vec<Patch>) -> Vec<(Patch, Spot)> {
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
    let mut all = Vec::new();
    for key in order {
        let patches = groups.remove(&key).unwrap_or_default();
        let (group, section) = key;
        let there = |near| Spot { near, section };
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
        if near.is_some() {
            all.extend(patches.into_iter().map(|patch| (there(near.copied()), patch)));
            continue;
        }
        let (title, words) = match group.title {
            Some(n) => (page.sheet().texts[n].clone(), Words::Old(n)),
            None => (title(&group.name, Point::ZERO), Words::Title(group.name)),
        };
        let patch = under_title(title, words, patches);
        all.push((there(old_place(reading, page, &patch)), patch));
    }
    let ties = ties::patches(&reading.circuit).into_iter();
    all.extend(ties.map(|(section, patch)| (Spot { near: None, section }, patch)));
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

/// Puts texts above or below the patches that their parts are on.
fn add_notes(reading: &Reading, page: &Page, patches: &mut [Patch]) {
    let sheet = page.sheet();
    let is_of = |note: &Note, patch: &Patch| {
        patch
            .symbols
            .iter()
            .any(|s| match reading.circuit.pieces[s.piece].origin {
                Origin::Again(n) => sheet.symbols[n].uuid == note.part,
                Origin::New(_) => false,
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
        let Some(patch) = patches.iter_mut().find(|patch| is_of(note, patch)) else {
            continue;
        };
        let area = patch.area();
        let to = if note.is_above {
            let bottom = Cell::new(area.min.x, area.min.y - 2).point();
            Point::new(bottom.x, bottom.y - (room.max.y - room.min.y))
        } else {
            Cell::new(area.min.x, area.max.y + 2).point()
        };
        let by = to - room.min;
        patch.solid.push(Area::under(Rect {
            min: room.min + by,
            max: room.max + by,
        }));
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
