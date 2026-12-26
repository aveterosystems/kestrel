//! The style of a sheet after an edit. It has to be there at every step of a drag, so nothing looks for a place among
//! everything on the sheet here: a text that was moved off its symbol stays as far from its own place as it was, and
//! finds a better one when the sheet is drawn as a whole again.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use ecad_model::*;
use ecad_nets::{Item, Page};

use super::{
    SymbolStyle,
    texts::{self, Shifts},
};
use crate::schematic::SheetScene;

/// The schematic as one use of a sheet is drawn in the style of `whole`, which is the sheet from before. `fresh` and
/// `now` are as in [`SheetScene::patched`].
pub(in crate::schematic) fn follow(
    whole: &SheetScene,
    schematic: &Schematic,
    instance: usize,
    fresh: &HashSet<Item>,
    now: impl Fn(Item) -> Option<Item>,
) -> Schematic {
    let style = &whole.style;
    let fitted = style
        .variant
        .as_ref()
        .map(|variant| schematic.fitted(variant, instance));
    let schematic = fitted.as_ref().unwrap_or(schematic);
    let mut out = schematic.clone();
    let own = Page::new(schematic, instance).filter(|_| style.symbols != SymbolStyle::AsDrawn);
    let (Some(own), Some(was)) = (own, Page::new(&whole.schematic, whole.instance)) else {
        return out;
    };
    let (own, was, drawn) = (own.sheet(), was.sheet(), whole.sheet());
    let library = library(own, was, drawn, style.symbols);
    if !Arc::ptr_eq(&library, &own.library) {
        let at = schematic.instances[instance].sheet;
        Arc::make_mut(&mut out.sheets)[at] = Arc::new(Sheet { library, ..own.clone() });
    }
    let kept = kept(own, was, now);
    let mut shifts = still_shifted(own, was, drawn, &kept);
    if let Some(page) = Page::new(&out, instance) {
        for item in fresh {
            let Item::Symbol(i) = *item else { continue };
            // One that is new or was turned has nothing to keep.
            let def = own.symbols[i as usize].def.filter(|_| !kept.contains_key(&i));
            let found = def.and_then(|def| style.symbols.other(own.library.get(def)?));
            shifts.extend(found.map_or(vec![], |found| texts::make_own_room(&page, i as usize, style, &found)));
        }
    }
    texts::shift(&mut out, instance, &shifts);
    out
}

/// The symbols in the style, taken from the sheet from before as far as it has them.
fn library(own: &Sheet, was: &Sheet, drawn: &Sheet, style: SymbolStyle) -> Arc<Vec<Arc<SymbolDef>>> {
    if Arc::ptr_eq(&own.library, &was.library) {
        return drawn.library.clone();
    }
    let known = |def: &Arc<SymbolDef>| was.library.iter().position(|old| Arc::ptr_eq(old, def));
    let redrawn = own.library.iter().map(|def| match known(def) {
        Some(n) => drawn.library[n].clone(),
        None => style.redrawn(def, style.other(def).as_ref()),
    });
    Arc::new(redrawn.collect())
}

/// Where the symbols that still lie the same way were on the list from before, by their numbers now.
fn kept(own: &Sheet, was: &Sheet, now: impl Fn(Item) -> Option<Item>) -> HashMap<u32, usize> {
    let still = |(n, old): (usize, &Symbol)| {
        let Item::Symbol(i) = now(Item::Symbol(n as u32))? else {
            return None;
        };
        let symbol = own.symbols.get(i as usize)?;
        let lies = |symbol: &Symbol| (symbol.place.angle, symbol.mirror);
        (lies(symbol) == lies(old)).then_some((i, n))
    };
    was.symbols.iter().enumerate().filter_map(still).collect()
}

/// The texts that were moved off their symbols, and have not been moved by hand since.
fn still_shifted(own: &Sheet, was: &Sheet, drawn: &Sheet, kept: &HashMap<u32, usize>) -> Shifts {
    if Arc::ptr_eq(&was.symbols, &drawn.symbols) {
        return vec![];
    }
    let of_symbol = |(&i, &n): (&u32, &usize)| {
        let (symbol, was, drawn) = (&own.symbols[i as usize], &was.symbols[n], &drawn.symbols[n]);
        let fields = was.properties.iter().zip(&drawn.properties).enumerate();
        let shifts = fields.filter_map(move |(k, (old, drawn))| {
            let by = drawn.text.at - old.text.at;
            let field = symbol.properties.get(k).filter(|_| by != Point::ZERO)?;
            let stays = field.name == old.name && field.text.at - symbol.place.at == old.text.at - was.place.at;
            stays.then_some(((i as usize, k), by))
        });
        shifts.collect::<Shifts>()
    };
    kept.iter().flat_map(of_symbol).collect()
}
