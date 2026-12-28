//! Drawing what is on a sheet anew, with nothing but places changed.
//!
//! Somebody may have drawn the sheet by hand, so all of it has to be there afterwards. Texts beside parts, titles and
//! frames are looked for, nets keep their names, and what can't be kept is refused with a word on what to do.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::Page;

use crate::circuit::{read, titled};
use crate::drawing::unfit;
use crate::panels::{Settling, found};
use crate::run::finished;
use crate::{Drawing, Error, Request, Watch};

/// Arranges the symbols of a sheet anew, or `only` some, by their uuids. Those go back to where they were, as far as
/// there is room, and a whole sheet is laid out from the upper left on.
///
/// Every pin stays on its net and every net keeps its name, on all uses of the sheet, so a board sees no difference.
/// Symbols keep their references and uuids. Locked ones stay where they are.
pub fn rearrange(schematic: &Schematic, sheet: u32, only: &[Arc<str>], watch: Watch) -> Result<Drawing, Error> {
    watch.check()?;
    let Some(here) = schematic.sheets.get(sheet as usize) else {
        return unfit(format!("The schematic has no sheet {sheet}."));
    };
    let is_locked = |symbol: &Symbol| symbol.src.is_some_and(|src| here.locked.contains(&src));
    let is_wanted = |symbol: &Symbol| only.is_empty() || only.contains(&symbol.uuid);
    let parts = here.symbols.iter().enumerate();
    let parts = parts.filter(|(_, symbol)| is_wanted(symbol) && is_part(here, symbol));
    let (locked, free): (Vec<_>, Vec<_>) = parts.partition(|(_, symbol)| is_locked(symbol));
    let chosen: BTreeSet<usize> = free.into_iter().map(|(n, _)| n).collect();
    if chosen.is_empty() {
        return unfit(match locked.is_empty() {
            true => "There are no parts to arrange.",
            false => "All the parts are locked. Unlock some first.",
        });
    }
    let request = Request {
        sheet,
        ..Request::default()
    };
    if only.is_empty()
        && locked.is_empty()
        && let Some(settling) = in_frames(schematic, sheet, &chosen)
    {
        let reading = read(schematic, &request, Some(&chosen), Some(settling))?;
        return finished(schematic, &request, reading, watch);
    }
    let mut reading = read(schematic, &request, Some(&chosen), None)?;
    reading.goes_back = !only.is_empty();
    finished(schematic, &request, reading, watch)
}

/// How a sheet is to be shared by its blocks, if all of it can be in frames: they have some already, or every part
/// stands under a title and nobody has drawn anything between them.
fn in_frames(schematic: &Schematic, sheet: u32, chosen: &BTreeSet<usize>) -> Option<Settling> {
    let instance = schematic.instances.iter().position(|i| i.sheet == sheet as usize)?;
    let page = Page::new(schematic, instance)?;
    let here = page.sheet();
    let found = found(&page);
    if !found.panels.is_empty() {
        return found.is_whole().then(|| Settling::anew(&here.title));
    }
    let titled = titled(&page, chosen);
    let is_plain = here.shapes.is_empty() && here.children.is_empty() && here.texts.len() == titled?;
    is_plain.then(|| Settling::anew(&here.title))
}

/// Whether a symbol is drawn like a part. One that only names a supply goes with the wires, and a logo stays.
fn is_part(sheet: &Sheet, symbol: &Symbol) -> bool {
    let Some(def) = symbol.def.and_then(|def| sheet.library.get(def)) else {
        return false;
    };
    let mut pins = def.units.iter().flat_map(|unit| &unit.pins).peekable();
    pins.peek().is_some() && (!def.power || pins.any(|pin| pin.kind != PinKind::PowerIn))
}
