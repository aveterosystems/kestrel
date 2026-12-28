//! What a step did, so that everything worked out from the schematic can catch up with it alone.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::Item;

use super::item::SheetItem;

/// The items of one step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    /// Items that are still there but not as they were, in order, with the numbers they have now.
    pub changed: Vec<SheetItem>,
    /// Items that are gone, in order, with the numbers they had before.
    pub removed: Vec<SheetItem>,
    /// Items that are new or back again, in order, with the numbers they have now.
    pub added: Vec<SheetItem>,
    /// Whether sheets were added, removed, renamed or given another page.
    pub sheets: bool,
    /// Whether other findings are accepted, or a kind of them is as bad as before no longer.
    pub checks: bool,
    /// Whether wires cross another way, on every sheet.
    pub wire_hops: bool,
    /// Every sheet that is not as it was.
    pub touched: Vec<u32>,
    /// Items that are gone or have another number now.
    moved: HashMap<SheetItem, Option<SheetItem>>,
}

impl Change {
    /// What differs from one version of a schematic to another.
    pub fn between(old: &Schematic, new: &Schematic) -> Self {
        let mut change = Self {
            sheets: !Arc::ptr_eq(&old.instances, &new.instances) && old.instances != new.instances,
            checks: !Arc::ptr_eq(&old.check_settings, &new.check_settings) && old.check_settings != new.check_settings,
            wire_hops: old.wire_hops != new.wire_hops,
            ..Self::default()
        };
        let empty = Arc::new(Sheet::default());
        for n in 0..old.sheets.len().max(new.sheets.len()) {
            let one = |s: &Schematic| s.sheets.get(n).unwrap_or(&empty).clone();
            let (old, new) = (one(old), one(new));
            if !Arc::ptr_eq(&old, &new) {
                change.touched.push(n as u32);
                change.compare(n as u32, &old, &new);
            }
        }
        change
    }

    pub fn is_empty(&self) -> bool {
        self.is_checks_alone() && !self.checks
    }

    /// Whether all is as it was but what the project makes of the findings.
    pub fn is_checks_alone(&self) -> bool {
        self.touched.is_empty() && !self.sheets && !self.wire_hops
    }

    /// The number an item has after the step, or `None` when it is gone.
    pub fn follow(&self, item: SheetItem) -> Option<SheetItem> {
        if let Some(now) = self.moved.get(&item) {
            return *now;
        }
        // A part of something is where that is.
        let of = |whole: Item| {
            let now = self.moved.get(&SheetItem { item: whole, ..item });
            now.copied().unwrap_or(Some(SheetItem { item: whole, ..item }))
        };
        let part = match item.item {
            Item::Pin(n, k) => of(Item::Symbol(n)).map(|s| (s.item, k)),
            Item::Field(n, k) => of(Item::Symbol(n)).map(|s| (s.item, k)),
            Item::SheetPin(n, k) => of(Item::Sheet(n)).map(|s| (s.item, k)),
            Item::Cell(n, k) => of(Item::Table(n)).map(|s| (s.item, k)),
            _ => return Some(item),
        };
        let now = match (item.item, part?) {
            (Item::Pin(..), (Item::Symbol(n), k)) => Item::Pin(n, k),
            (Item::Field(..), (Item::Symbol(n), k)) => Item::Field(n, k),
            (_, (Item::Sheet(n), k)) => Item::SheetPin(n, k),
            (_, (Item::Table(n), k)) => Item::Cell(n, k),
            _ => return None,
        };
        Some(SheetItem { item: now, ..item })
    }

    fn compare(&mut self, sheet: u32, old: &Sheet, new: &Sheet) {
        let mut list = Lists { change: self, sheet };
        list.compare(Item::Symbol, &old.symbols, &new.symbols, |s| s.src);
        list.compare(Item::Wire, &old.wires, &new.wires, |w| w.src);
        list.compare(Item::Junction, &old.junctions, &new.junctions, |j| j.src);
        list.compare(Item::NoConnect, &crosses(old), &crosses(new), |c| c.1);
        list.compare(Item::BusEntry, &entries(old), &entries(new), |e| e.1);
        list.compare(Item::Label, &old.labels, &new.labels, |l| l.src);
        list.compare(Item::Sheet, &old.children, &new.children, |c| c.src);
        list.compare(Item::Shape, &old.shapes, &new.shapes, |s| s.src);
        list.compare(Item::Text, &old.texts, &new.texts, |t| t.src);
        list.compare(Item::Picture, &old.pictures, &new.pictures, |p| p.src);
        list.compare(Item::Table, &old.tables, &new.tables, |t| t.src);
        let fields = |s: &Symbol| s.properties.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        list.compare_parts(
            (Item::Symbol, Item::Field),
            &old.symbols,
            &new.symbols,
            |s| s.src,
            fields,
        );
        let pins = |c: &ChildSheet| c.pins.iter().map(|p| (p.src, p.text.clone())).collect::<Vec<_>>();
        list.compare_parts(
            (Item::Sheet, Item::SheetPin),
            &old.children,
            &new.children,
            |c| c.src,
            pins,
        );
        let cells = |t: &Table| t.cells.iter().map(|cell| cell.src).collect::<Vec<_>>();
        list.compare_parts((Item::Table, Item::Cell), &old.tables, &new.tables, |t| t.src, cells);
        for list in [&mut self.changed, &mut self.removed, &mut self.added] {
            list.sort_unstable();
        }
    }
}

fn crosses(sheet: &Sheet) -> Vec<(Point, Source)> {
    let marks = sheet.no_connects.iter().zip(sheet.no_connect_sources.iter());
    marks.map(|(at, src)| (*at, *src)).collect()
}

fn entries(sheet: &Sheet) -> Vec<((Point, Point), Source)> {
    let entries = sheet.bus_entries.iter().zip(sheet.bus_entry_sources.iter());
    entries.map(|(ends, src)| (*ends, *src)).collect()
}

/// A part of an item, such as a field, by the places of both.
type PartOf = fn(u32, u32) -> Item;

struct Lists<'c> {
    change: &'c mut Change,
    sheet: u32,
}

impl Lists<'_> {
    /// Finds what changed in one list, where each item has a number of its own. The lines of a drawing
    /// share one, and keep their order.
    fn compare<T: PartialEq>(&mut self, kind: fn(u32) -> Item, old: &[T], new: &[T], src: fn(&T) -> Source) {
        if std::ptr::eq(old, new) {
            return;
        }
        let item = |n: usize| SheetItem {
            sheet: self.sheet,
            item: kind(n as u32),
        };
        let numbered = |list: &[T]| {
            let mut seen: HashMap<Source, u32> = HashMap::new();
            let keys = list.iter().map(|one| {
                let nth = seen.entry(src(one)).or_insert(0);
                *nth += 1;
                (src(one), *nth)
            });
            keys.collect::<Vec<_>>()
        };
        let (old_keys, new_keys) = (numbered(old), numbered(new));
        let places: HashMap<_, usize> = new_keys.iter().enumerate().map(|(n, key)| (*key, n)).collect();
        let mut known = vec![false; new.len()];
        for (n, key) in old_keys.iter().enumerate() {
            let Some(&now) = places.get(key) else {
                self.change.removed.push(item(n));
                self.change.moved.insert(item(n), None);
                continue;
            };
            known[now] = true;
            if now != n {
                self.change.moved.insert(item(n), Some(item(now)));
            }
            if old[n] != new[now] {
                self.change.changed.push(item(now));
            }
        }
        let added = known.iter().enumerate().filter(|(_, known)| !**known);
        self.change.added.extend(added.map(|(n, _)| item(n)));
    }

    /// Finds where the parts of items went whose lists of parts changed.
    fn compare_parts<T, K: PartialEq>(
        &mut self,
        (whole, part): (fn(u32) -> Item, PartOf),
        old: &[T],
        new: &[T],
        src: fn(&T) -> Source,
        keys: fn(&T) -> Vec<K>,
    ) {
        if std::ptr::eq(old, new) {
            return;
        }
        let on = |item: Item| SheetItem {
            sheet: self.sheet,
            item,
        };
        for (n, one) in old.iter().enumerate() {
            let now = self.change.moved.get(&on(whole(n as u32))).copied();
            let Some(m) = now.unwrap_or(Some(on(whole(n as u32)))).and_then(|i| number(i.item)) else {
                continue;
            };
            let Some(other) = new.get(m as usize).filter(|other| src(other) == src(one)) else {
                continue;
            };
            let (was, is) = (keys(one), keys(other));
            if was == is {
                continue;
            }
            for (k, key) in was.iter().enumerate() {
                let now = is.iter().position(|other| other == key);
                let now = now.or((was.len() == is.len()).then_some(k));
                let now = now.map(|k| on(part(m, k as u32)));
                self.change.moved.insert(on(part(n as u32, k as u32)), now);
            }
        }
    }
}

fn number(item: Item) -> Option<u32> {
    match item {
        Item::Symbol(n) | Item::Sheet(n) | Item::Table(n) => Some(n),
        _ => None,
    }
}
