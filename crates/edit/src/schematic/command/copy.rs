//! Copying items, on a schematic or to another one.
//!
//! What becomes of references is as in KiCad's `eeschema/tools/sch_editor_control.cpp` (Paste).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::Item;

use super::Error;
use super::number::number_new;
use crate::schematic::contacts;
use crate::schematic::draft::{Draft, check_place};
use crate::schematic::item::{Picked, SheetItem, by_sheet};
use crate::schematic::motion::{Motion, carry};
use crate::schematic::names::new_uuid;
use crate::schematic::uses::{Below, follow_first_use, without_number};
use crate::schematic::wiring::tidy;
use crate::schematic::work::Work;

/// What symbols that were copied are called. Power symbols always get a number, which nobody sees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum References {
    /// The next free number after their own, as KiCad does while it numbers new parts by itself.
    #[default]
    Next,
    /// A question mark in place of their number.
    Clear,
    /// As they were, even if that makes two of one.
    Keep,
}

/// Copied items. They stay as they were when they were copied, whatever happens to the schematic.
#[derive(Clone, Debug)]
pub struct Clipboard {
    /// The schematic they are from, which costs nothing to keep.
    from: Schematic,
    items: Work,
    sheet: u32,
}

impl Clipboard {
    /// Copies things from one sheet. `instance` is the use of it that is shown, whose references are taken.
    pub fn copy(schematic: &Schematic, instance: usize, items: &[SheetItem]) -> Result<Self, Error> {
        let path = schematic.instances.get(instance).map(|i| i.path.clone());
        Self::take(schematic, path, items)
    }

    fn take(schematic: &Schematic, path: Option<Arc<str>>, items: &[SheetItem]) -> Result<Self, Error> {
        if items
            .iter()
            .any(|i| matches!(i.item, Item::Field(..) | Item::SheetPin(..)))
        {
            return Err(Error::Unfit("Parts of a symbol or sheet can't be copied on their own."));
        }
        let mut sheets = by_sheet(schematic, items)?.into_iter();
        let (Some((sheet, items)), None) = (sheets.next(), sheets.next()) else {
            return Err(Error::Unfit("Copy things from one sheet at a time."));
        };
        let mut work = Work::on(&schematic.sheets[sheet as usize]);
        let picked = Picked::of(&work, &items)?;
        work.keep(&picked.whole);
        for symbol in &mut work.symbols {
            let shown = symbol
                .instances
                .iter()
                .find(|i| Some(&i.path) == path.as_ref())
                .cloned();
            symbol.instances = shown.or(symbol.instances.first().cloned()).into_iter().collect();
            follow_first_use(symbol);
        }
        Ok(Self {
            from: schematic.clone(),
            items: work,
            sheet,
        })
    }

    /// The box round the places where the copied items join others, to put them where the pointer is.
    pub fn area(&self) -> Rect {
        let texts = self.items.texts.iter().map(|t| t.at);
        let mut around = Rect::around(contacts::all(&self.items).into_iter().map(|c| c.at).chain(texts));
        self.items.symbols.iter().for_each(|s| around.add(s.place.at));
        for child in &self.items.children {
            around.add(child.at);
            around.add(child.at + Point::new(child.size.0, child.size.1));
        }
        for shape in &self.items.shapes {
            shape.kind.clone().each_point(|p| around.add(*p));
        }
        let tables = self.items.tables.iter().map(Table::area);
        for area in self.items.pictures.iter().map(Picture::area).chain(tables) {
            around.add(area.min);
            around.add(area.max);
        }
        around
    }

    pub(super) fn paste(&self, draft: &mut Draft, sheet: u32, by: Point, references: References) -> Result<(), Error> {
        check_place(by)?;
        // The aliases of a loaded schematic are never written to, so sharing them means the same files.
        let aliases = |s: &Schematic| s.sheets.first().map(|s| s.bus_aliases.clone());
        let same = match (aliases(&self.from), aliases(draft.before())) {
            (Some(a), Some(b)) => Arc::ptr_eq(&a, &b),
            _ => false,
        };
        let mut new = self.items.clone();
        let all = Picked {
            whole: new.sources().into_iter().collect(),
            ..Picked::default()
        };
        carry(&mut new, &all, Motion::Shift(by));
        let paths = draft.paths_of(sheet)?;
        let children = self.find_sheets(draft, &mut new, sheet, same)?;
        let work = draft.sheet(sheet)?;
        let mut names = Names {
            same,
            by_src: HashMap::new(),
        };
        new.symbols
            .iter_mut()
            .try_for_each(|s| settle_symbol(s, &self.items, work, &paths, references))?;
        new.children.iter_mut().for_each(|c| name_child(c, work, same));
        let made: HashSet<u32> = all
            .whole
            .iter()
            .map(|&src| names.new_source(&self.items, work, src))
            .collect();
        if !same {
            forget_sources(&mut new);
        }
        let symbols: HashSet<u32> = new
            .symbols
            .iter()
            .filter_map(|s| names.by_src.get(&s.src?).copied())
            .collect();
        new.each_source(|src| *src = src.and_then(|src| names.by_src.get(&src).copied()));
        new.areas = new
            .areas
            .iter()
            .filter_map(|src| names.by_src.get(src).copied())
            .collect();
        let places: Vec<Point> = contacts::all(&new).into_iter().map(|c| c.at).collect();
        work.extend(new);
        tidy(work, places, &made);
        let below: Vec<Arc<str>> = paths
            .iter()
            .flat_map(|p| children.iter().map(move |c| format!("{p}/{c}").into()))
            .collect();
        number_new(draft, sheet, symbols, &below, references == References::Next)
    }

    /// Gives child sheets new uuids, says which sheets they stand for, and returns the uuids.
    fn find_sheets(&self, draft: &mut Draft, new: &mut Work, on: u32, same: bool) -> Result<Vec<Arc<str>>, Error> {
        let below = Below::of(&self.from);
        let mut uuids = Vec::new();
        for child in &mut new.children {
            let stands_for = below.sheet(self.sheet, &child.uuid);
            let known = if same {
                stands_for
            } else {
                let file = stands_for.map(|n| self.from.sheets[n as usize].file.clone());
                let file = file.unwrap_or(child.file.clone());
                Some(
                    draft
                        .sheet_of_file(&file)
                        .ok_or(Error::Unfit("The file for a copied sheet isn't in this project."))?,
                )
            };
            child.uuid = new_uuid();
            uuids.push(child.uuid.clone());
            if let Some(sheet) = known {
                draft.below.set(on, &child.uuid, sheet);
            }
            draft.uses_change();
        }
        Ok(uuids)
    }
}

/// Puts copies beside the items they are copies of.
pub(super) fn duplicate(
    draft: &mut Draft,
    items: &[SheetItem],
    by: Point,
    references: References,
) -> Result<(), Error> {
    for (sheet, items) in by_sheet(draft.before(), items)? {
        Clipboard::take(draft.before(), None, &items)?.paste(draft, sheet, by, references)?;
    }
    Ok(())
}

/// The new numbers of copied things.
struct Names {
    same: bool,
    by_src: HashMap<u32, u32>,
}

impl Names {
    fn new_source(&mut self, from: &Work, to: &mut Work, src: u32) -> u32 {
        let origin = from.origin(Some(src)).filter(|_| self.same);
        let new = to.foreign_source(origin).unwrap_or(src);
        self.by_src.insert(src, new);
        new
    }
}

fn settle_symbol(
    s: &mut Symbol,
    from: &Work,
    to: &mut Work,
    paths: &[Arc<str>],
    references: References,
) -> Result<(), Error> {
    s.uuid = new_uuid();
    if let Some(def) = s.def.and_then(|d| from.library.get(d)) {
        let plain = def.plain.and_then(|p| from.library.get(p));
        s.def = Some(to.take_in(&s.id, def, plain)?);
    }
    let was = s.instances.first().cloned();
    let (reference, unit) = was.map_or(("U?".into(), s.unit), |i| (i.reference, i.unit));
    let reference: Arc<str> = match references {
        References::Clear => without_number(&reference).into(),
        _ => reference,
    };
    let instance = |path: &Arc<str>| SymbolInstance {
        path: path.clone(),
        reference: reference.clone(),
        unit,
        variants: Vec::new(),
    };
    s.instances = paths.iter().map(instance).collect();
    follow_first_use(s);
    Ok(())
}

/// Two sheets on one sheet cannot have the same name, as their nets would.
fn name_child(child: &mut ChildSheet, work: &Work, same: bool) {
    let is_taken = |name: &str| work.children.iter().any(|c| *c.name == *name);
    if is_taken(&child.name) {
        let base = child.name.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned();
        let free = (1u32..).map(|n| format!("{base}{n}")).find(|name| !is_taken(name));
        child.name = free.unwrap_or_default().into();
        if let Some(field) = child.properties.iter_mut().find(|p| &*p.name == "Sheetname") {
            field.text.text = child.name.clone();
        }
    }
    if !same {
        child.properties.iter_mut().for_each(|p| p.text.src = None);
    }
}

/// Parts of things from another project say nothing about the files of this one.
fn forget_sources(work: &mut Work) {
    let fields = work.symbols.iter_mut().flat_map(|s| &mut s.properties);
    let fields = fields.chain(work.labels.iter_mut().flat_map(|l| &mut l.properties));
    fields.for_each(|p| p.text.src = None);
    for pin in work.children.iter_mut().flat_map(|c| &mut c.pins) {
        pin.src = None;
        pin.properties.iter_mut().for_each(|p| p.text.src = None);
    }
}
