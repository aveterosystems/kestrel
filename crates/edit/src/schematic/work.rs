//! A sheet while a command works on it.
//!
//! Every item has a number of its own here, its `src`, which it keeps for good. So a command may take out and
//! add what it likes, and what became of each item is found afterwards.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::Item;

/// A mark that says that nothing is joined there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cross {
    pub at: Point,
    pub src: Source,
}

/// The short slanted line between a wire and a bus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Entry {
    pub from: Point,
    pub to: Point,
    pub src: Source,
}

#[derive(Clone, Debug)]
pub(super) struct Work {
    /// The sheet as it was.
    base: Arc<Sheet>,
    pub library: Arc<Vec<Arc<SymbolDef>>>,
    pub symbols: Vec<Symbol>,
    pub wires: Vec<Wire>,
    pub junctions: Vec<Junction>,
    pub crosses: Vec<Cross>,
    pub entries: Vec<Entry>,
    pub labels: Vec<Label>,
    pub children: Vec<ChildSheet>,
    pub shapes: Vec<SchShape>,
    /// Which shapes are the outline of an area with rules.
    pub areas: HashSet<u32>,
    pub texts: Vec<SchText>,
    pub pictures: Vec<Picture>,
    pub tables: Vec<Table>,
    pub locked: Arc<HashSet<u32>>,
    pub file: Arc<str>,
    pub title: Title,
    made: Vec<Option<(u32, u32)>>,
}

/// Shares the lists that are as they were, so that a step takes no room for them.
struct Kept {
    all: bool,
}

impl Kept {
    fn list<T: PartialEq>(&mut self, old: &Arc<T>, new: Arc<T>) -> Arc<T> {
        if Arc::ptr_eq(old, &new) || *old == new {
            return old.clone();
        }
        self.all = false;
        new
    }
}

impl Work {
    pub fn on(sheet: &Arc<Sheet>) -> Self {
        let source = |sources: &[Source], n: usize| sources.get(n).copied().flatten();
        let crosses = sheet.no_connects.iter().enumerate().map(|(n, &at)| Cross {
            at,
            src: source(&sheet.no_connect_sources, n),
        });
        let entries = sheet.bus_entries.iter().enumerate().map(|(n, &(from, to))| Entry {
            from,
            to,
            src: source(&sheet.bus_entry_sources, n),
        });
        let areas = sheet.rule_areas.iter();
        let mut work = Self {
            library: sheet.library.clone(),
            symbols: sheet.symbols.to_vec(),
            wires: sheet.wires.to_vec(),
            junctions: sheet.junctions.to_vec(),
            crosses: crosses.collect(),
            entries: entries.collect(),
            labels: sheet.labels.to_vec(),
            children: sheet.children.to_vec(),
            shapes: sheet.shapes.to_vec(),
            areas: areas.filter_map(|&n| sheet.shapes.get(n as usize)?.src).collect(),
            texts: sheet.texts.to_vec(),
            pictures: sheet.pictures.to_vec(),
            tables: sheet.tables.to_vec(),
            locked: sheet.locked.clone(),
            file: sheet.file.clone(),
            title: sheet.title.clone(),
            made: sheet.made.to_vec(),
            base: sheet.clone(),
        };
        work.number();
        work
    }

    /// A sheet on which everything has a number.
    pub fn numbered(sheet: &Arc<Sheet>) -> Arc<Sheet> {
        Self::on(sheet).done()
    }

    /// Gives a number to what has none, which is only so on a sheet that is from no file.
    fn number(&mut self) {
        let mut made = std::mem::take(&mut self.made);
        self.each_source(|src| {
            if src.is_none() {
                *src = Some(MADE + made.len() as u32);
                made.push(None);
            }
        });
        self.made = made;
    }

    pub fn each_source(&mut self, change: impl FnMut(&mut Source)) {
        let symbols = self.symbols.iter_mut().map(|s| &mut s.src);
        let marks = self.wires.iter_mut().map(|w| &mut w.src);
        let marks = marks.chain(self.junctions.iter_mut().map(|j| &mut j.src));
        let marks = marks.chain(self.crosses.iter_mut().map(|c| &mut c.src));
        let marks = marks.chain(self.entries.iter_mut().map(|e| &mut e.src));
        let rest = self.labels.iter_mut().map(|l| &mut l.src);
        let rest = rest.chain(self.children.iter_mut().map(|c| &mut c.src));
        let rest = rest.chain(self.shapes.iter_mut().map(|s| &mut s.src));
        let rest = rest.chain(self.texts.iter_mut().map(|t| &mut t.src));
        let rest = rest.chain(self.pictures.iter_mut().map(|p| &mut p.src));
        let rest = rest.chain(self.tables.iter_mut().map(|t| &mut t.src));
        symbols.chain(marks).chain(rest).for_each(change);
    }

    /// The sheet as it is now, which is the very same when nothing on it changed.
    pub fn done(self) -> Arc<Sheet> {
        let (places, place_sources) = self.crosses.iter().map(|c| (c.at, c.src)).unzip();
        let (ends, end_sources) = self.entries.iter().map(|e| ((e.from, e.to), e.src)).unzip();
        let areas = (0..).zip(&self.shapes);
        let areas = areas.filter(|(_, s)| s.src.is_some_and(|src| self.areas.contains(&src)));
        let areas = areas.map(|(n, _)| n).collect();
        let base = &self.base;
        let mut kept = Kept { all: true };
        let sheet = Sheet {
            library: kept.list(&base.library, self.library),
            rule_areas: kept.list(&base.rule_areas, Arc::new(areas)),
            symbols: kept.list(&base.symbols, Arc::new(self.symbols)),
            wires: kept.list(&base.wires, Arc::new(self.wires)),
            junctions: kept.list(&base.junctions, Arc::new(self.junctions)),
            no_connects: kept.list(&base.no_connects, Arc::new(places)),
            no_connect_sources: kept.list(&base.no_connect_sources, Arc::new(place_sources)),
            bus_entries: kept.list(&base.bus_entries, Arc::new(ends)),
            bus_entry_sources: kept.list(&base.bus_entry_sources, Arc::new(end_sources)),
            labels: kept.list(&base.labels, Arc::new(self.labels)),
            children: kept.list(&base.children, Arc::new(self.children)),
            shapes: kept.list(&base.shapes, Arc::new(self.shapes)),
            texts: kept.list(&base.texts, Arc::new(self.texts)),
            pictures: kept.list(&base.pictures, Arc::new(self.pictures)),
            tables: kept.list(&base.tables, Arc::new(self.tables)),
            locked: kept.list(&base.locked, self.locked),
            made: Arc::new(self.made),
            file: self.file.clone(),
            title: self.title.clone(),
            ..(**base).clone()
        };
        if kept.all && sheet.file == base.file && sheet.title == base.title {
            self.base
        } else {
            Arc::new(sheet)
        }
    }

    /// The number of something new.
    pub fn new_source(&mut self) -> Source {
        self.made.push(None);
        Some(MADE + self.made.len() as u32 - 1)
    }

    /// The number of a copy of the thing with the number `src` on this sheet.
    pub fn copy_source(&mut self, src: Source) -> Source {
        let origin = self.origin(src);
        self.made.push(origin);
        Some(MADE + self.made.len() as u32 - 1)
    }

    /// What a thing here is from, to copy it to another sheet.
    pub fn origin(&self, src: Source) -> Option<(u32, u32)> {
        origin_of(&self.made, self.base.origin, src)
    }

    /// The number of a copy of something on another sheet, which `origin` says.
    pub fn foreign_source(&mut self, origin: Option<(u32, u32)>) -> Source {
        self.made.push(origin);
        Some(MADE + self.made.len() as u32 - 1)
    }

    /// Gives cells that are new in a table a number, to tell them from the others.
    pub fn number_cells(&mut self, table: &mut Table) {
        for cell in table.cells.iter_mut().filter(|cell| cell.src.is_none()) {
            cell.src = self.new_source();
        }
    }

    /// The number of an item as a whole.
    pub fn src(&self, item: Item) -> Source {
        match item {
            Item::Symbol(n) | Item::Pin(n, _) | Item::Field(n, _) => self.symbols.get(n as usize)?.src,
            Item::Wire(n) => self.wires.get(n as usize)?.src,
            Item::Junction(n) => self.junctions.get(n as usize)?.src,
            Item::NoConnect(n) => self.crosses.get(n as usize)?.src,
            Item::BusEntry(n) => self.entries.get(n as usize)?.src,
            Item::Label(n) => self.labels.get(n as usize)?.src,
            Item::Sheet(n) | Item::SheetPin(n, _) => self.children.get(n as usize)?.src,
            Item::Shape(n) => self.shapes.get(n as usize)?.src,
            Item::Text(n) => self.texts.get(n as usize)?.src,
            Item::Picture(n) => self.pictures.get(n as usize)?.src,
            Item::Table(n) | Item::Cell(n, _) => self.tables.get(n as usize)?.src,
        }
    }

    /// The numbers of all there is.
    pub fn sources(&self) -> BTreeSet<u32> {
        let mut all = BTreeSet::new();
        self.clone().each_source(|src| all.extend(*src));
        all
    }

    /// Takes out all but what has one of these numbers.
    pub fn keep(&mut self, kept: &HashSet<u32>) {
        let gone = self.sources().into_iter().filter(|src| !kept.contains(src));
        self.remove(&gone.collect());
    }

    /// Adds all there is on another sheet, which has numbers of this one already.
    pub fn extend(&mut self, other: Self) {
        self.symbols.extend(other.symbols);
        self.wires.extend(other.wires);
        self.junctions.extend(other.junctions);
        self.crosses.extend(other.crosses);
        self.entries.extend(other.entries);
        self.labels.extend(other.labels);
        self.children.extend(other.children);
        self.shapes.extend(other.shapes);
        self.areas.extend(other.areas);
        self.texts.extend(other.texts);
        self.pictures.extend(other.pictures);
        self.tables.extend(other.tables);
    }

    /// Takes out what has one of these numbers.
    pub fn remove(&mut self, gone: &HashSet<u32>) {
        let stays = |src: Source| !src.is_some_and(|src| gone.contains(&src));
        self.symbols.retain(|s| stays(s.src));
        self.wires.retain(|w| stays(w.src));
        self.junctions.retain(|j| stays(j.src));
        self.crosses.retain(|c| stays(c.src));
        self.entries.retain(|e| stays(e.src));
        self.labels.retain(|l| stays(l.src));
        self.children.retain(|c| stays(c.src));
        self.shapes.retain(|s| stays(s.src));
        self.texts.retain(|t| stays(t.src));
        self.pictures.retain(|p| stays(p.src));
        self.tables.retain(|t| stays(t.src));
    }
}

/// What a thing is from: a file that was read and a number in it. `sheet` is the `origin` of its sheet.
pub(super) fn origin_of(made: &[Option<(u32, u32)>], sheet: Option<u32>, src: Source) -> Option<(u32, u32)> {
    match src?.checked_sub(MADE) {
        Some(n) => *made.get(n as usize)?,
        None => Some((sheet?, src?)),
    }
}
