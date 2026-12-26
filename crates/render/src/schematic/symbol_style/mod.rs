//! Drawing the symbols of a schematic the European or the American way, whatever its files hold.
//!
//! A symbol is known by its pins and by what is drawn between them, as most projects keep copies under names of
//! their own. Whatever is not drawn just so stays as it is, and so do all pin ends.
//!
//! - `strokes`: what a body is drawn with, and the shapes that go on the sheet for it
//! - `kinds`: the symbols that have two styles, each with both of its bodies
//! - `measured`: plain resistors and capacitors of any other size
//! - `matching`: which kind a symbol is, and in which style it is drawn
//! - `texts`: texts that make room for the new body, and `room`: where there is some
//! - `follow`: a sheet that is being edited, in the style it was in
//! - `real_symbols`: tests of all this on KiCad's library and projects

mod follow;
mod kinds;
mod matching;
mod measured;
#[cfg(test)]
mod real_symbols;
mod room;
mod strokes;
#[cfg(test)]
mod tests;
mod texts;

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Nets, Page};
use serde::{Deserialize, Serialize};

pub(super) use follow::follow;
use matching::Found;

use super::SheetStyle;

/// How resistors, capacitors and other symbols that look different in Europe and America are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolStyle {
    #[default]
    AsDrawn,
    /// IEC 60617: a resistor is a box.
    European,
    /// ANSI Y32.2: a resistor is a zigzag.
    American,
}

impl SheetStyle {
    /// The schematic as one use of a sheet is drawn in this style and variant: its symbols, and its texts where they can be read.
    /// The nets and all numbers of items stay as they are.
    pub(super) fn apply(&self, schematic: &Schematic, instance: usize, nets: Option<&Nets>) -> Schematic {
        let fitted = self.variant.as_ref().map(|variant| schematic.fitted(variant, instance));
        let schematic = fitted.as_ref().unwrap_or(schematic);
        let mut out = schematic.clone();
        let sheet = schematic.instances.get(instance).map(|i| i.sheet);
        let Some((sheet, own)) = sheet.and_then(|sheet| Some((sheet, schematic.sheets.get(sheet)?))) else {
            return out;
        };
        let found: Vec<Option<Found>> = own.library.iter().map(|def| self.symbols.other(def)).collect();
        if found.iter().any(Option::is_some) {
            let library = own.library.iter().zip(&found);
            let redrawn = library.map(|(def, found)| self.symbols.redrawn(def, found.as_ref()));
            Arc::make_mut(&mut out.sheets)[sheet] = Arc::new(Sheet {
                library: Arc::new(redrawn.collect()),
                ..(**own).clone()
            });
            let page = Page::new(&out, instance).map(|page| Page { nets, ..page });
            let shifts = page.map_or(vec![], |page| texts::make_room(&page, self, &found));
            texts::shift(&mut out, instance, &shifts);
        }
        out
    }
}

impl SymbolStyle {
    /// A symbol in this style. `found` is what it is, if it is drawn in the other one.
    fn redrawn(self, def: &Arc<SymbolDef>, found: Option<&Found>) -> Arc<SymbolDef> {
        found.map_or_else(|| def.clone(), |found| Arc::new(self.swapped(def, found)))
    }

    /// What a symbol is, if it is drawn in the other style.
    fn other(self, def: &SymbolDef) -> Option<Found> {
        if self == Self::AsDrawn {
            return None;
        }
        matching::find(def).filter(|found| found.style != self)
    }

    /// The symbol with the other body in place of its own. What else is drawn, such as the arrow of a potentiometer,
    /// stays.
    fn swapped(self, def: &SymbolDef, found: &Found) -> SymbolDef {
        let side = usize::from(self == Self::American);
        let mut out = def.clone();
        let mut is_body = found.is_body.iter();
        let mut body = Some(found.body(self));
        for unit in &mut out.units {
            let before = unit.shapes.len();
            unit.shapes.retain(|_| !is_body.next().is_some_and(|&is| is));
            if unit.shapes.len() < before {
                unit.shapes
                    .extend(body.take().into_iter().flatten().map(strokes::Stroke::shape));
            }
            for pin in &mut unit.pins {
                if let Some(known) = found.kind.pins.iter().find(|known| known.is(pin)) {
                    pin.length = known.lengths[side];
                }
            }
        }
        out
    }
}
