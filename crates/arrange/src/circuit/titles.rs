//! Which parts stand under which title on the sheet, so that a group that is drawn again stays one.
//!
//! Nothing in a KiCad file says it. A title stands at the upper left corner of its group, so a part belongs to one
//! above it and left of it, with no other title between. Where that leaves several, it goes by its wires.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Nets, Page};

use crate::writing::TITLE;

/// Groups of which every part is drawn again.
#[derive(Clone, Debug, Default)]
pub(super) struct Groups {
    /// The name of the group of each symbol, by its uuid.
    pub names: HashMap<Arc<str>, Arc<str>>,
    /// The titles, by their places among the texts of the sheet. They are written anew.
    pub titles: Vec<usize>,
}

impl Groups {
    pub fn of(page: &Page, nets: &Nets, again: &BTreeSet<usize>) -> Self {
        let sheet = page.sheet();
        let is_title = |text: &SchText| text.style.bold && text.style.size.1 == TITLE && text.boxed.is_none();
        let titles: Vec<usize> = (0..sheet.texts.len()).filter(|&n| is_title(&sheet.texts[n])).collect();
        if titles.is_empty() {
            return Self::default();
        }
        let is_part = |n: &usize| sheet.symbols[*n].def.is_some_and(|def| !is_supply(&sheet.library[def]));
        let parts: Vec<usize> = (0..sheet.symbols.len()).filter(is_part).collect();
        let under = assign(page, nets, &titles, &parts);
        let is_whole = |title: &usize| {
            let mut here = parts.iter().filter(|part| under.get(part) == Some(title)).peekable();
            here.peek().is_some() && here.all(|part| again.contains(part))
        };
        let titles: Vec<usize> = titles.into_iter().filter(is_whole).collect();
        let named = under.iter().filter(|(_, title)| titles.contains(title));
        let names = named.map(|(&part, &title)| (sheet.symbols[part].uuid.clone(), sheet.texts[title].text.clone()));
        Self {
            names: names.collect(),
            titles,
        }
    }
}

/// Whether a symbol only names a net. A flag for a supply is drawn like a part.
fn is_supply(def: &SymbolDef) -> bool {
    let mut pins = def.units.iter().flat_map(|unit| &unit.pins);
    def.power && pins.all(|pin| pin.kind == PinKind::PowerIn)
}

/// The title of each part that has one.
fn assign(page: &Page, nets: &Nets, titles: &[usize], parts: &[usize]) -> BTreeMap<usize, usize> {
    let sheet = page.sheet();
    let at = |title: usize| sheet.texts[title].at;
    let is_before = |a: Point, b: Point| a.x <= b.x && a.y <= b.y;
    let candidates = |part: usize| -> Vec<usize> {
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
