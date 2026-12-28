//! A schematic while a command works on it.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ecad_model::*;

use super::change::Change;
use super::command::{Error, Outcome};
use super::item::SheetItem;
use super::uses::{self, Below};
use super::work::Work;

pub(super) struct Draft<'s> {
    before: &'s Schematic,
    /// The sheets there are, with those that were added. What is open is newer than what is here.
    sheets: Vec<Arc<Sheet>>,
    open: BTreeMap<u32, Work>,
    /// Which sheet each child sheet stands for.
    pub below: Below,
    /// Page numbers for uses that are new or get another one, by their paths.
    pub pages: HashMap<Arc<str>, Arc<str>>,
    uses_changed: bool,
    /// What the project makes of the findings.
    pub checks: Arc<CheckSettings>,
    /// How wires cross.
    pub wire_hops: WireHops,
    /// What was left alone because it is locked.
    pub locked: Vec<SheetItem>,
}

impl<'s> Draft<'s> {
    pub fn new(before: &'s Schematic) -> Self {
        Self {
            before,
            sheets: before.sheets.to_vec(),
            open: BTreeMap::new(),
            below: Below::of(before),
            pages: HashMap::new(),
            uses_changed: false,
            checks: before.check_settings.clone(),
            wire_hops: before.wire_hops,
            locked: Vec::new(),
        }
    }

    pub fn before(&self) -> &'s Schematic {
        self.before
    }

    /// A sheet to work on.
    pub fn sheet(&mut self, n: u32) -> Result<&mut Work, Error> {
        let sheet = self.sheets.get(n as usize).ok_or(Error::NoSheet(n))?;
        Ok(self.open.entry(n).or_insert_with(|| Work::on(sheet)))
    }

    /// The symbols on a sheet as they are now, and its drawings of them.
    pub fn symbols(&self, n: usize) -> (&[Symbol], &[Arc<SymbolDef>]) {
        let sheet = &self.sheets[n];
        let open = self.open.get(&(n as u32));
        open.map_or((&sheet.symbols, &sheet.library), |work| (&work.symbols, &work.library))
    }

    pub fn sheet_count(&self) -> usize {
        self.sheets.len()
    }

    pub fn children(&self, n: u32) -> &[ChildSheet] {
        let open = self.open.get(&n);
        open.map_or(&self.sheets[n as usize].children, |work| &work.children)
    }

    /// The file of a sheet, relative to the project.
    pub fn file(&self, n: u32) -> Arc<str> {
        self.open
            .get(&n)
            .map_or(&self.sheets[n as usize].file, |work| &work.file)
            .clone()
    }

    /// Which of the files that were read a sheet is from.
    pub fn origin(&self, n: usize) -> Option<u32> {
        self.sheets[n].origin
    }

    /// The sheet that is kept in a file, which is named as in [`Sheet::file`].
    pub fn sheet_of_file(&self, file: &str) -> Option<u32> {
        (0..self.sheets.len() as u32).find(|&n| self.file(n).eq_ignore_ascii_case(file))
    }

    /// The paths of all uses of a sheet.
    pub fn paths_of(&self, sheet: u32) -> Result<Vec<Arc<str>>, Error> {
        let uses = self.uses()?.into_iter();
        Ok(uses.filter(|i| i.sheet == sheet as usize).map(|i| i.path).collect())
    }

    /// Adds a sheet that no child sheet stands for yet, and returns its number.
    pub fn add_sheet(&mut self, sheet: Sheet) -> u32 {
        self.sheets.push(Arc::new(sheet));
        self.sheets.len() as u32 - 1
    }

    /// Says that child sheets or pages changed, so that the uses of the sheets are found anew.
    pub fn uses_change(&mut self) {
        self.uses_changed = true;
    }

    /// The sheet with the lists as they are now.
    fn now(&self, n: usize) -> Arc<Sheet> {
        let open = self.open.get(&(n as u32));
        open.map_or_else(|| self.sheets[n].clone(), |work| work.clone().done())
    }

    /// The uses of all sheets as they are now.
    pub fn uses(&self) -> Result<Vec<SheetInstance>, Error> {
        if !self.uses_changed {
            return Ok(self.before.instances.to_vec());
        }
        let sheets: Vec<Arc<Sheet>> = (0..self.sheets.len()).map(|n| self.now(n)).collect();
        uses::find(self.before, &sheets, &self.below, &self.pages)
    }

    pub fn finish(mut self) -> Result<Outcome, Error> {
        self.name_uses()?;
        let instances = self.uses()?;
        for (n, work) in std::mem::take(&mut self.open) {
            self.sheets[n as usize] = work.done();
        }
        let same = |(a, b): (&Arc<Sheet>, &Arc<Sheet>)| Arc::ptr_eq(a, b);
        let old = self.before;
        let is_same = self.sheets.len() == old.sheets.len() && self.sheets.iter().zip(old.sheets.iter()).all(same);
        let schematic = if is_same && instances == *old.instances {
            Schematic {
                check_settings: self.checks,
                wire_hops: self.wire_hops,
                ..old.clone()
            }
        } else {
            Schematic {
                sheets: Arc::new(self.sheets),
                instances: Arc::new(instances),
                variables: old.variables.clone(),
                check_settings: self.checks,
                wire_hops: self.wire_hops,
            }
        };
        let far = schematic
            .sheets
            .iter()
            .zip(old.sheets.iter().map(Some).chain(std::iter::repeat(None)));
        for (new, old) in far {
            if !old.is_some_and(|old| Arc::ptr_eq(old, new)) {
                check_places(new)?;
            }
        }
        Ok(Outcome {
            change: Change::between(old, &schematic),
            schematic,
            locked: self.locked,
        })
    }

    /// Gives every symbol a reference in each use of its sheet that is new, and drops those of uses that went.
    pub fn name_uses(&mut self) -> Result<(), Error> {
        if !self.uses_changed {
            return Ok(());
        }
        let instances = self.uses()?;
        let mut paths: BTreeMap<usize, Vec<&Arc<str>>> = BTreeMap::new();
        instances
            .iter()
            .for_each(|i| paths.entry(i.sheet).or_default().push(&i.path));
        for n in 0..self.sheets.len() {
            let paths = paths.get(&n).map_or(&[][..], |p| p);
            let fits = |s: &Symbol| s.instances.iter().map(|i| &i.path).eq(paths.iter().copied());
            let symbols = self
                .open
                .get(&(n as u32))
                .map_or(&*self.sheets[n].symbols, |w| &w.symbols);
            if paths.is_empty() || symbols.iter().all(fits) {
                continue;
            }
            for symbol in &mut self.sheet(n as u32)?.symbols {
                uses::name_in_every_use(symbol, paths);
            }
        }
        Ok(())
    }
}

/// KiCad keeps places in 32 bits, a little short of the full range, in steps of 100 nm.
const FARTHEST: Nm = (i32::MAX as Nm - 10) * 100;

pub(super) fn check_place(p: Point) -> Result<(), Error> {
    let fits = |v: Nm| (-FARTHEST..=FARTHEST).contains(&v);
    if fits(p.x) && fits(p.y) {
        Ok(())
    } else {
        Err(Error::Unfit("That's too far away."))
    }
}

fn check_places(sheet: &Sheet) -> Result<(), Error> {
    let wires = sheet.wires.iter().flat_map(|w| [w.start, w.end]);
    let marks = sheet
        .junctions
        .iter()
        .map(|j| j.at)
        .chain(sheet.no_connects.iter().copied());
    let entries = sheet.bus_entries.iter().flat_map(|e| [e.0, e.1]);
    let parts = sheet
        .symbols
        .iter()
        .map(|s| s.place.at)
        .chain(sheet.labels.iter().map(|l| l.at));
    let children = sheet
        .children
        .iter()
        .flat_map(|c| [c.at, c.at + Point::new(c.size.0, c.size.1)]);
    let all = wires.chain(marks).chain(entries).chain(parts).chain(children);
    let all = all.chain(sheet.pictures.iter().map(|p| p.at));
    let all = all.chain(sheet.tables.iter().flat_map(|t| [t.area().min, t.area().max]));
    let around = Rect::around(all.chain(sheet.texts.iter().map(|t| t.at)));
    if around.is_empty() {
        return Ok(());
    }
    check_place(around.min)?;
    check_place(around.max)
}
