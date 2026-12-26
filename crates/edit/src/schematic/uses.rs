//! Where each sheet is used, and what its symbols are called there.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::*;

use super::command::Error;

/// Sheets that hold each other many times over could fill the memory.
const MOST_USES: usize = 10_000;

/// Which sheet each child sheet stands for, by the sheet it is on and its uuid.
#[derive(Clone, Debug, Default)]
pub(super) struct Below(HashMap<(u32, Arc<str>), u32>);

impl Below {
    pub fn of(schematic: &Schematic) -> Self {
        let uses = schematic.instances.iter();
        let known = uses.filter_map(|one| {
            let parent = schematic.instances.get(one.parent?)?;
            let uuid = one.path.rsplit('/').next()?;
            Some(((parent.sheet as u32, uuid.into()), one.sheet as u32))
        });
        Self(known.collect())
    }

    pub fn sheet(&self, on: u32, child: &str) -> Option<u32> {
        self.0.get(&(on, child.into())).copied()
    }

    pub fn set(&mut self, on: u32, child: &Arc<str>, sheet: u32) {
        self.0.insert((on, child.clone()), sheet);
    }
}

/// Every use of every sheet, in the order in which files are read.
pub(super) fn find(
    before: &Schematic,
    sheets: &[Arc<Sheet>],
    below: &Below,
    pages: &HashMap<Arc<str>, Arc<str>>,
) -> Result<Vec<SheetInstance>, Error> {
    let old: HashMap<&str, &SheetInstance> = before.instances.iter().map(|i| (&*i.path, i)).collect();
    let page_of = |path: &Arc<str>| {
        let old = || old.get(&**path).map(|i| i.page.clone());
        pages.get(path).cloned().or_else(old).unwrap_or_default()
    };
    let mut uses: Vec<SheetInstance> = before.instances.first().cloned().into_iter().collect();
    if let Some(top) = uses.first_mut() {
        top.page = page_of(&top.path);
    }
    let mut at = 0;
    while at < uses.len() {
        let on = uses[at].sheet;
        for child in sheets.get(on).iter().flat_map(|s| s.children.iter()) {
            let Some(sheet) = below.sheet(on as u32, &child.uuid) else {
                continue;
            };
            let mut above = std::iter::successors(Some(at), |&n| uses[n].parent);
            if above.any(|n| uses[n].sheet == sheet as usize) {
                return Err(Error::Unfit("A sheet can't contain itself."));
            }
            if uses.len() == MOST_USES {
                return Err(Error::Unfit("That would create more than 10,000 sheets."));
            }
            let path: Arc<str> = format!("{}/{}", uses[at].path, child.uuid).into();
            uses.push(SheetInstance {
                sheet: sheet as usize,
                parent: Some(at),
                name: child.name.clone(),
                page: page_of(&path),
                path,
            });
        }
        at += 1;
    }
    Ok(uses)
}

/// Gives a symbol one instance for each of the paths. In a use that is new it has no number yet, as two parts
/// cannot have the same.
pub(super) fn name_in_every_use(symbol: &mut Symbol, paths: &[&Arc<str>]) {
    let given = std::mem::take(&mut symbol.instances);
    let usual = given.first().map(|i| (i.reference.clone(), i.unit));
    let usual = usual.unwrap_or_else(|| (field(symbol, "Reference").unwrap_or_default(), symbol.unit));
    for &path in paths {
        let own = given.iter().find(|i| i.path == *path).cloned();
        symbol.instances.push(own.unwrap_or_else(|| SymbolInstance {
            path: path.clone(),
            reference: without_number(&usual.0).into(),
            unit: usual.1,
            variants: Vec::new(),
        }));
    }
    follow_first_use(symbol);
}

/// Makes what a symbol says of itself agree with what it is where its sheet is first used, as files have it.
pub(super) fn follow_first_use(symbol: &mut Symbol) {
    let Some(first) = symbol.instances.first() else {
        return;
    };
    symbol.unit = first.unit;
    if let Some(field) = symbol.properties.iter_mut().find(|p| &*p.name == "Reference")
        && field.text.text != first.reference
    {
        field.text.text = first.reference.clone();
    }
}

pub(super) fn field(symbol: &Symbol, name: &str) -> Option<Arc<str>> {
    let field = symbol.properties.iter().find(|p| &*p.name == name);
    field.map(|p| p.text.text.clone())
}

/// A reference with a question mark in place of its number: `R?`.
pub(super) fn without_number(reference: &str) -> String {
    let letters = reference.trim_end_matches(|c: char| c.is_ascii_digit() || c == '?');
    format!("{letters}?")
}
