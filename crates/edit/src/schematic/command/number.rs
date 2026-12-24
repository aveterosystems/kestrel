//! Numbering the parts of a schematic.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use ecad_model::*;

use super::Error;
use super::counting::{Count, Order, Part, Rules, count};
use crate::schematic::draft::Draft;
use crate::schematic::item::{Picked, SheetItem, by_sheet};
use crate::schematic::uses::{field, follow_first_use, without_number};

/// How parts get their numbers. The usual one gives numbers to all that have none, and changes no others.
#[derive(Clone, Debug, Default)]
pub struct Numbering {
    pub parts: Parts,
    pub order: Order,
    pub count: Count,
    /// Whether parts that have a number get another one too. Units of one part stay together.
    pub again: bool,
    /// Whether units are put together anew by where they are, and not by the references they had.
    pub regroup_units: bool,
    /// Whether parts that share a number with another part get a new one, as KiCad only reports.
    pub split_repeated: bool,
}

/// Which parts.
#[derive(Clone, Debug, Default)]
pub enum Parts {
    #[default]
    All,
    /// Those on some uses of sheets, places in [`Schematic::instances`].
    On(Vec<usize>),
    /// Some symbols, on one use of their sheet or on all.
    Chosen { items: Vec<SheetItem>, on: Option<usize> },
}

/// A use of a symbol, as places in the lists of uses and symbols.
#[derive(Clone, Copy, Debug)]
struct Spot {
    instance: usize,
    symbol: usize,
}

impl Numbering {
    pub(super) fn carry_out(&self, draft: &mut Draft) -> Result<(), Error> {
        let chosen = Chosen::of(draft, &self.parts)?;
        let rules = Rules {
            order: self.order,
            count: self.count,
            from_own: false,
            split_repeated: self.split_repeated,
        };
        run(draft, &chosen, rules, self.again, self.regroup_units)
    }
}

/// Gives numbers to symbols that have just been put on a sheet, and to those on uses below these paths. Without
/// `all`, only to power symbols, whose numbers nobody sees.
pub(super) fn number_new(
    draft: &mut Draft,
    sheet: u32,
    srcs: HashSet<u32>,
    below: &[Arc<str>],
    all: bool,
) -> Result<(), Error> {
    draft.name_uses()?;
    let uses = draft.uses()?;
    let is_below = |path: &str| below.iter().any(|b| path == &**b || path.starts_with(&format!("{b}/")));
    let below = uses
        .iter()
        .enumerate()
        .filter(|(_, u)| is_below(&u.path))
        .map(|(n, _)| n);
    let chosen = Chosen {
        whole: below.collect(),
        some: BTreeMap::from([(sheet, srcs)]),
        on: None,
        all: false,
        only_power: !all,
    };
    let rules = Rules {
        from_own: true,
        ..Rules::default()
    };
    run(draft, &chosen, rules, true, false)
}

/// Puts question marks in place of numbers.
pub(super) fn clear(draft: &mut Draft, parts: &Parts) -> Result<(), Error> {
    let chosen = Chosen::of(draft, parts)?;
    let uses = draft.uses()?;
    for (n, one) in uses.iter().enumerate() {
        for symbol in &mut draft.sheet(one.sheet as u32)?.symbols {
            if chosen.has(n, one.sheet, symbol.src) {
                let known = reference(symbol, &one.path);
                rename(symbol, &one.path, &without_number(&known));
            }
        }
    }
    Ok(())
}

/// The uses of symbols a command is about.
struct Chosen {
    all: bool,
    /// Uses of which every symbol is meant.
    whole: HashSet<usize>,
    /// Symbols by their sheets.
    some: BTreeMap<u32, HashSet<u32>>,
    /// The only use on which those are meant.
    on: Option<usize>,
    only_power: bool,
}

impl Chosen {
    fn of(draft: &mut Draft, parts: &Parts) -> Result<Self, Error> {
        let mut chosen = Self {
            all: false,
            whole: HashSet::new(),
            some: BTreeMap::new(),
            on: None,
            only_power: false,
        };
        match parts {
            Parts::All => chosen.all = true,
            Parts::On(uses) => chosen.whole = uses.iter().copied().collect(),
            Parts::Chosen { items, on } => {
                chosen.on = *on;
                for (sheet, items) in by_sheet(draft.before(), items)? {
                    let picked = Picked::of(draft.sheet(sheet)?, &items)?;
                    let fields = picked.fields.iter().map(|(symbol, _)| *symbol);
                    chosen
                        .some
                        .insert(sheet, picked.whole.iter().copied().chain(fields).collect());
                }
            }
        }
        Ok(chosen)
    }

    fn has(&self, instance: usize, sheet: usize, src: Source) -> bool {
        let some = self
            .some
            .get(&(sheet as u32))
            .filter(|_| self.on.is_none_or(|on| on == instance));
        let is_one = some.zip(src).is_some_and(|(some, src)| some.contains(&src));
        self.all || self.whole.contains(&instance) || is_one
    }
}

fn run(draft: &mut Draft, chosen: &Chosen, rules: Rules, again: bool, regroup: bool) -> Result<(), Error> {
    let uses = draft.uses()?;
    let (mut spots, mut parts) = (Vec::new(), Vec::new());
    for (n, one) in uses.iter().enumerate() {
        let (symbols, library) = draft.symbols(one.sheet);
        for (k, symbol) in symbols.iter().enumerate() {
            let def = symbol.def.and_then(|d| library.get(d));
            let mut part = part_of(symbol, def.map(|d| &**d), one, n);
            let is_meant = !chosen.only_power || part.letters.starts_with('#');
            part.is_chosen = is_meant && chosen.has(n, one.sheet, symbol.src);
            spots.push(Spot { instance: n, symbol: k });
            parts.push(part);
        }
    }
    let groups = if regroup {
        Vec::new()
    } else {
        groups(&parts, again, rules.from_own)
    };
    for part in parts.iter_mut().filter(|p| p.is_chosen) {
        part.is_new |= again;
    }
    let old: Vec<Option<u32>> = parts.iter().map(|p| p.number).collect();
    count(&mut parts, rules, &groups);
    for ((spot, part), old) in spots.iter().zip(&parts).zip(old) {
        let Some(number) = part.number.filter(|_| part.is_chosen && part.number != old) else {
            continue;
        };
        let one = &uses[spot.instance];
        if let Some(symbol) = draft.sheet(one.sheet as u32)?.symbols.get_mut(spot.symbol) {
            rename(symbol, &one.path, &format!("{}{number}", part.letters));
        }
    }
    Ok(())
}

fn part_of(symbol: &Symbol, def: Option<&SymbolDef>, on: &SheetInstance, n: usize) -> Part {
    let own = symbol.instances.iter().find(|i| i.path == on.path);
    let reference = reference(symbol, &on.path);
    let letters = reference.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = reference[letters.len()..].parse().ok();
    Part {
        // A reference that is all digits has no letters to number it by, so it is left alone.
        is_new: number.is_none(),
        number,
        letters: letters.trim_end_matches('?').to_owned(),
        unit: own.map_or(symbol.unit, |i| i.unit),
        has_units: def.is_some_and(|d| d.units.iter().any(|u| u.unit > 1)),
        value: field(symbol, "Value").unwrap_or_default(),
        kind: symbol.id.rsplit(':').next().unwrap_or_default().into(),
        page: on.page.parse().unwrap_or(n as u32 + 1),
        at: symbol.place.at,
        uuid: symbol.uuid.clone(),
        is_chosen: false,
    }
}

/// The chosen units that have one reference. When all get new numbers, those with a unit twice are not one part.
/// Pasted ones are, as the second is a copy of the first.
fn groups(parts: &[Part], again: bool, pasted: bool) -> Vec<Vec<usize>> {
    let mut groups: BTreeMap<(&str, u32), Vec<usize>> = BTreeMap::new();
    for (n, part) in parts.iter().enumerate().filter(|(_, p)| p.has_units && p.is_chosen) {
        if let Some(number) = part.number {
            groups.entry((&part.letters, number)).or_default().push(n);
        }
    }
    let is_one = |group: &Vec<usize>| {
        let units: HashSet<u32> = group.iter().map(|&n| parts[n].unit).collect();
        !again || pasted || units.len() == group.len()
    };
    groups.into_values().filter(is_one).collect()
}

fn reference(symbol: &Symbol, path: &str) -> Arc<str> {
    let own = symbol.instances.iter().find(|i| *i.path == *path);
    let own = own.map(|i| i.reference.clone()).filter(|r| !r.is_empty());
    own.or_else(|| field(symbol, "Reference").filter(|r| !r.is_empty()))
        .unwrap_or("U?".into())
}

/// Gives a symbol another reference in one use of its sheet.
pub(super) fn rename(symbol: &mut Symbol, path: &str, reference: &str) {
    if let Some(own) = symbol.instances.iter_mut().find(|i| *i.path == *path)
        && *own.reference != *reference
    {
        own.reference = reference.into();
        follow_first_use(symbol);
    }
}
