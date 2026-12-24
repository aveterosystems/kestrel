//! The drawings of symbols that a sheet holds for itself.
//!
//! What a drawing is called when another one has its name already is ported from KiCad's
//! `eeschema/sch_screen.cpp`. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;

use super::command::Error;
use super::work::Work;

impl Work {
    /// Takes in a drawing for a symbol with the library name `id`, and returns its place. One that is the same as
    /// a drawing the sheet has is that drawing. `plain` is the one it is made from when functions are chosen for
    /// pins of it.
    pub fn take_in(
        &mut self,
        id: &Arc<str>,
        def: &Arc<SymbolDef>,
        plain: Option<&Arc<SymbolDef>>,
    ) -> Result<usize, Error> {
        let Some(plain) = plain else {
            return self.take_in_plain(id, def);
        };
        let at = self.take_in_plain(id, plain)?;
        let chosen = def.chosen_functions(plain);
        Ok(self.with_functions(at, &chosen))
    }

    /// The place of the drawing at `plain` with these functions for its pins.
    pub fn with_functions(&mut self, plain: usize, chosen: &[(Arc<str>, Arc<str>)]) -> usize {
        let Some(def) = self
            .library
            .get(plain)
            .and_then(|def| def.with_functions(plain, chosen))
        else {
            return plain;
        };
        let known = self
            .library
            .iter()
            .position(|d| d.plain == Some(plain) && d.units == def.units);
        known.unwrap_or_else(|| self.add_drawing(def))
    }

    fn take_in_plain(&mut self, id: &Arc<str>, def: &Arc<SymbolDef>) -> Result<usize, Error> {
        if let Some(at) = self.library.iter().position(|d| Arc::ptr_eq(d, def)) {
            return Ok(at);
        }
        if def.written.is_none() {
            return Err(Error::Unfit("The drawing of that symbol is not known."));
        }
        let bare = without_sources(def);
        let used: HashSet<usize> = self.symbols.iter().filter_map(|s| self.plain_drawing(s.def?)).collect();
        // The first name is its own, and then come `R_1`, `R_2` and so on, which have no library in front.
        let short = id.rsplit(':').next().unwrap_or(id);
        for n in 0.. {
            let name: Arc<str> = if n == 0 {
                id.clone()
            } else {
                format!("{short}_{n}").into()
            };
            let named = |(at, d): &(usize, &Arc<SymbolDef>)| d.id == name && d.plain.is_none() && *at < usize::MAX;
            let mut same_name = self.library.iter().enumerate().filter(named);
            if let Some((at, _)) = same_name.clone().find(|(_, d)| without_sources(d) == bare) {
                return Ok(at);
            }
            // A drawing that no symbol uses any more leaves the file, and its name with it.
            if !same_name.any(|(at, _)| used.contains(&at)) {
                return Ok(self.add_drawing(SymbolDef {
                    id: name,
                    ..(**def).clone()
                }));
            }
        }
        Err(Error::Unfit("The drawing of that symbol is not known."))
    }

    /// The place of the drawing as the library has it.
    pub fn plain_drawing(&self, def: usize) -> Option<usize> {
        Some(self.library.get(def)?.plain.unwrap_or(def))
    }

    fn add_drawing(&mut self, def: SymbolDef) -> usize {
        // Drawings are only ever added, so that their places hold and the file crate knows which are new.
        Arc::make_mut(&mut self.library).push(Arc::new(def));
        self.library.len() - 1
    }
}

/// A drawing without what says where it is from, to compare it with another.
fn without_sources(def: &SymbolDef) -> SymbolDef {
    let mut def = SymbolDef {
        id: "".into(),
        written: None,
        ..def.clone()
    };
    for property in &mut def.properties {
        property.text.src = None;
    }
    for unit in &mut def.units {
        unit.shapes.iter_mut().for_each(|s| s.src = None);
        unit.texts.iter_mut().for_each(|t| t.src = None);
    }
    def
}
