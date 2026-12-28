//! Which parts stand under which title on the sheet, so that a group that is drawn again stays one.
//!
//! Nothing in a KiCad file says it. A title stands at the upper left corner of its group, so a part belongs to one
//! above it and left of it, with no other title between. Where that leaves several, it goes by its wires.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Nets, Page};

use super::Group;
use super::notes::{Note, notes};
use crate::layout::body_rooms;
use crate::panels::{Found, Panel};
use crate::sections::Sections;
use crate::squares::Area;
use crate::symbols::extent;
use crate::writing::TITLE;

/// The groups of a sheet.
#[derive(Clone, Debug, Default)]
pub(super) struct Groups {
    /// The name of the group of each symbol that is drawn again, by its uuid.
    pub names: HashMap<Arc<str>, Group>,
    /// The titles of groups of which every part is drawn again, by their places among the texts of the sheet. They
    /// are written anew.
    pub titles: Vec<usize>,
    /// Texts that go with parts.
    pub notes: Vec<Note>,
    /// The other groups, which stay under their titles, and what they cover.
    pub standing: BTreeMap<Arc<str>, Area>,
}

impl Groups {
    /// The groups of the parts in `again`. With `sections` everything on the sheet has to be kept, so titles that
    /// others wrote count too, and texts beside parts go with them.
    pub fn of(page: &Page, nets: &Nets, again: &BTreeSet<usize>, sections: Option<&Sections>, found: &Found) -> Self {
        let sheet = page.sheet();
        let is_ours = |text: &SchText| text.style.bold && text.style.size.1 == TITLE && text.boxed.is_none();
        let ours = || (0..sheet.texts.len()).filter(|&n| is_ours(&sheet.texts[n])).collect();
        let titles: Vec<usize> = sections.map_or_else(ours, |sections| sections.titles().to_vec());
        let notes = sections.map_or_else(Vec::new, |sections| notes(page, again, sections));
        if titles.is_empty() {
            return Self {
                notes,
                ..Self::default()
            };
        }
        let is_part = |n: &usize| sheet.symbols[*n].def.is_some_and(|def| !is_supply(&sheet.library[def]));
        let parts: Vec<usize> = (0..sheet.symbols.len()).filter(is_part).collect();
        let under = assign(page, nets, &titles, &parts, found);
        let is_whole = |title: &usize| {
            let part = |part: &usize| &*sheet.symbols[*part].uuid;
            let mut sections = under
                .iter()
                .filter(|(_, of)| *of == title)
                .filter_map(|(n, _)| Some(sections?.section(part(n))));
            let is_apart = sections
                .next()
                .is_some_and(|first| sections.any(|other| other != first));
            let mut here = parts.iter().filter(|part| under.get(part) == Some(title)).peekable();
            let is_open = |panel: &Panel| panel.title != *title || !panel.has_more();
            !is_apart
                && found.panels.iter().all(is_open)
                && here.peek().is_some()
                && here.all(|part| again.contains(part))
        };
        let (titles, others): (Vec<usize>, Vec<usize>) = titles.into_iter().partition(is_whole);
        let named = under.iter().filter(|(part, _)| again.contains(part));
        let group = |title: usize| {
            let name = sheet.texts[title].text.clone();
            let title = (sections.is_some() && titles.contains(&title)).then_some(title);
            Group { name, title }
        };
        let names = named.map(|(&part, &title)| (sheet.symbols[part].uuid.clone(), group(title)));
        let covered = |title: usize| {
            let text = &sheet.texts[title];
            let stays = under.iter().filter(|&(part, of)| *of == title && !again.contains(part));
            let bodies = stays.flat_map(|(&part, _)| body_rooms(page, &sheet.symbols[part]));
            let title = extent(&text.text, text.at, text.angle, &text.style);
            Area::under(bodies.fold(title, |all, room| all.union(room)))
        };
        let standing = others.into_iter().map(|n| (sheet.texts[n].text.clone(), covered(n)));
        Self {
            names: names.collect(),
            standing: standing.collect(),
            titles,
            notes,
        }
    }
}

/// Whether a symbol only names a net. A flag for a supply is drawn like a part.
pub(super) fn is_supply(def: &SymbolDef) -> bool {
    let mut pins = def.units.iter().flat_map(|unit| &unit.pins);
    def.power && pins.all(|pin| pin.kind == PinKind::PowerIn)
}

/// The title of each part that has one. In a frame that is the title of the frame.
fn assign(page: &Page, nets: &Nets, titles: &[usize], parts: &[usize], found: &Found) -> BTreeMap<usize, usize> {
    let sheet = page.sheet();
    let at = |title: usize| sheet.texts[title].at;
    let is_before = |a: Point, b: Point| a.x <= b.x && a.y <= b.y;
    let candidates = |part: usize| -> Vec<usize> {
        if let Some(panel) = found.of(part) {
            return titles.iter().copied().filter(|&title| title == panel.title).collect();
        }
        let is_loose = |&title: &usize| !found.panels.iter().any(|panel| panel.title == title);
        let titles: Vec<usize> = titles.iter().copied().filter(is_loose).collect();
        let place = sheet.symbols[part].place.at;
        let before: Vec<usize> = titles.iter().copied().filter(|&t| is_before(at(t), place)).collect();
        let is_nearest = |&t: &usize| !before.iter().any(|&other| other != t && is_before(at(t), at(other)));
        before.iter().copied().filter(is_nearest).collect()
    };
    let mut open: BTreeMap<usize, Vec<usize>> = parts.iter().map(|&part| (part, candidates(part))).collect();
    let mut under = BTreeMap::new();
    loop {
        let clear = open
            .iter()
            .find(|(_, titles)| titles.len() == 1)
            .map(|(&part, titles)| (part, titles[0]));
        // Without a clear one, the part that has most to do with the parts under one of its titles.
        let next = clear.or_else(|| {
            let votes = open
                .iter()
                .flat_map(|(&part, titles)| titles.iter().map(move |&title| (part, title)));
            let weigh = |(part, title): (usize, usize)| {
                let far = sheet.symbols[part].place.at.distance(at(title)) as i64;
                (
                    joined(page, nets, part, |other| under.get(&other) == Some(&title)),
                    -far,
                    part,
                    title,
                )
            };
            votes.map(weigh).max().map(|(_, _, part, title)| (part, title))
        });
        let Some((part, title)) = next else { return under };
        open.remove(&part);
        under.insert(part, title);
    }
}

/// How many nets without a supply lead from a part to others.
fn joined(page: &Page, nets: &Nets, part: usize, is_other: impl Fn(usize) -> bool) -> usize {
    let sheet = page.sheet();
    let has_supply = |items: &[Item]| {
        let mut symbols = items.iter().filter_map(|item| match item {
            Item::Pin(n, _) => sheet.symbols[*n as usize].def,
            _ => None,
        });
        symbols.any(|def| is_supply(&sheet.library[def]))
    };
    let here = nets
        .groups()
        .iter()
        .filter(|group| group.instance as usize == page.instance && !has_supply(&group.items));
    let leads = here.filter(|group| {
        let on = |wanted: &dyn Fn(usize) -> bool| {
            group
                .items
                .iter()
                .any(|item| matches!(item, Item::Pin(n, _) if wanted(*n as usize)))
        };
        on(&|n| n == part) && on(&is_other)
    });
    leads.count()
}
