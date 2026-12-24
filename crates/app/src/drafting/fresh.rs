//! New things that follow the pointer until they are put down, one after the other: symbols, labels and bus entries.
//!
//! What follows the pointer is made once, far away from everything else, and is only moved from there. When it is put
//! down it is made again in its place, so that a part with two pins on a wire opens that wire.

use std::sync::Arc;

use ecad_edit::schematic::{Command, New, NewSymbol, SheetItem};
use ecad_model::{Label, LabelKind, Point, Schematic, SymbolDef};
use ecad_nets::Item;
use gpui::{Context, Window};

use crate::{
    drafting::carried::Carried,
    drawings::schematic::GRID,
    workspace::{View, Workspace},
};

/// Where nothing else is that new things could join: ten metres off, on the grid.
pub(super) const FAR: Point = Point::new(8000 * GRID, 8000 * GRID);

/// What is put down, again and again.
#[derive(Clone, Debug)]
pub(crate) enum Template {
    Symbol(Box<NewSymbol>),
    /// With its text as people read it.
    Label(Label),
    /// The way from one end to the other.
    BusEntry(Point),
}

impl Template {
    pub(super) fn at(&self, at: Point) -> New {
        match self {
            Self::Symbol(symbol) => New::Symbol(Box::new(NewSymbol {
                at,
                ..(**symbol).clone()
            })),
            Self::Label(label) => New::Label(Label { at, ..label.clone() }),
            Self::BusEntry(way) => New::BusEntry(at, at + *way),
        }
    }

    /// Turns it as the one that was carried has been turned, and says where that is.
    fn follow(&mut self, schematic: &Schematic, item: SheetItem) -> Option<Point> {
        let sheet = schematic.sheets.get(item.sheet as usize)?;
        Some(match (self, item.item) {
            (Self::Symbol(new), Item::Symbol(n)) => {
                let symbol = sheet.symbols.get(n as usize)?;
                (new.angle, new.mirror) = (symbol.place.angle, symbol.mirror);
                symbol.place.at
            }
            (Self::Label(new), Item::Label(n)) => {
                let label = sheet.labels.get(n as usize)?;
                (new.angle, new.style) = (label.angle, label.style.clone());
                label.at
            }
            (Self::BusEntry(way), Item::BusEntry(n)) => {
                let (from, to) = *sheet.bus_entries.get(n as usize)?;
                *way = to - from;
                from
            }
            _ => return None,
        })
    }

    /// What follows the pointer once this one is down: the next unit of the part, another part, or the next name.
    pub(crate) fn next(self, reference: Option<Arc<str>>) -> Self {
        match self {
            Self::Symbol(mut symbol) => {
                let units = symbol.def.units.iter().map(|u| u.unit).max().unwrap_or(1);
                let has_more = symbol.unit < units && !symbol.def.power;
                (symbol.unit, symbol.reference) = match reference.filter(|_| has_more) {
                    Some(reference) => (symbol.unit + 1, Some(reference)),
                    None => (1, None),
                };
                Self::Symbol(symbol)
            }
            Self::Label(label) => Self::Label(Label {
                text: next_name(&label.text).into(),
                ..label
            }),
            entry @ Self::BusEntry(_) => entry,
        }
    }

    /// Whether it means nothing by itself. Labels of other kinds name something on another sheet as well.
    fn needs_a_wire(&self) -> bool {
        matches!(self, Self::Label(label) if label.kind == LabelKind::Local)
    }
}

/// The same name with the number at its end one higher, as D1 after D0. Without a number it is the same.
fn next_name(name: &str) -> String {
    let start = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (stem, number) = name.split_at(start);
    match number.parse::<u64>().ok().and_then(|n| n.checked_add(1)) {
        Some(next) => format!("{stem}{next:0width$}", width = number.len()),
        None => name.to_owned(),
    }
}

impl Workspace {
    /// Lets a symbol from a library follow the pointer over the schematic, whatever is on show now. A click puts it
    /// down with a number of its own, and then the next unit of it follows, or another one of the same. Space, X and
    /// Y turn it meanwhile, and Escape ends it.
    ///
    /// It has to come with its text, as from `ecad_kicad::load_symbol`, or it cannot be saved.
    pub(crate) fn place_symbol(&mut self, def: Arc<SymbolDef>, window: &mut Window, cx: &mut Context<Self>) {
        self.place_new(NewSymbol::new(def, Point::ZERO), window, cx);
    }

    fn place_new(&mut self, new: NewSymbol, window: &mut Window, cx: &mut Context<Self>) {
        if self.design.schematic.instances.is_empty() {
            return self.flash("There is no schematic to place it on.", cx);
        }
        self.put_back(cx);
        if self.view != View::Split || self.settings.layout.twin {
            self.set_view(View::Schematic, cx);
        }
        self.on_sheet = true;
        self.tool = if new.def.power { "power" } else { "symbol" };
        self.panes_focus[0].focus(window, cx);
        self.carry_fresh(Template::Symbol(Box::new(new)), cx);
    }

    /// Lets something new follow the pointer.
    pub(crate) fn carry_fresh(&mut self, template: Template, cx: &mut Context<Self>) {
        let command = self.adding(template.at(FAR));
        self.carry_new_on_sheet(&command, FAR, Some(template), cx);
    }

    /// The command that puts something on the sheet on show.
    pub(crate) fn adding(&self, new: New) -> Command {
        Command::Add {
            sheet: self.design.schematic.instances[self.sheet].sheet as u32,
            new: vec![new],
        }
    }

    /// Puts down what followed the pointer, and goes on with the next.
    pub(super) fn put_down(&mut self, carried: Carried, mut template: Template, cx: &mut Context<Self>) {
        let base = self.drafting.history.schematic();
        let item = carried.landed().first().copied();
        let at = item.and_then(|item| template.follow(carried.now.as_ref().map_or(base, |now| &now.schematic), item));
        let Some(at) = at else { return self.show_draft(cx) };
        if template.needs_a_wire() && self.click_lands(at, cx).joins.is_none() {
            self.drafting.carried = Some(carried);
            return self.flash("Click a wire or a pin to name it.", cx);
        }
        let Some(change) = self.draft(&self.adding(template.at(at)), cx) else {
            self.drafting.carried = Some(carried);
            return;
        };
        // The pieces of a wire that it opened are new as well, but nobody placed those.
        let is_wire = |item: &SheetItem| matches!(item.item, Item::Wire(_) | Item::Junction(_));
        let put: Vec<SheetItem> = change.added.iter().copied().filter(|item| !is_wire(item)).collect();
        self.selection = self.selection_of(&put);
        self.say_placed(&put, cx);
        let reference = change.added.iter().find_map(|item| self.reference_of(*item));
        self.carry_fresh(template.next(reference), cx);
    }

    /// Places another one of the symbol that is selected, with the same value.
    ///
    /// shortcut: only for parts that are in the design already, until the part browser calls `place_symbol`.
    pub(crate) fn place_another(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sheets = &self.design.schematic.sheets;
        let of = |item: &SheetItem| {
            let Item::Symbol(n) = item.item else { return None };
            let sheet = sheets.get(item.sheet as usize)?;
            let symbol = sheet.symbols.get(n as usize)?;
            Some(NewSymbol {
                like: symbol.properties.clone(),
                ..NewSymbol::new(sheet.library.get(symbol.def?)?.clone(), Point::ZERO)
            })
        };
        match self.chosen_on_sheets().iter().find_map(of) {
            Some(new) => self.place_new(new, window, cx),
            None => self.flash("Select a part first, to place another one like it.", cx),
        }
    }

    /// The reference of a symbol where its sheet is on show.
    fn reference_of(&self, item: SheetItem) -> Option<Arc<str>> {
        let Item::Symbol(n) = item.item else { return None };
        let schematic = &self.design.schematic;
        let symbol = schematic.sheets.get(item.sheet as usize)?.symbols.get(n as usize)?;
        let path = &schematic.instances.get(self.sheet)?.path;
        let here = symbol.instances.iter().find(|i| i.path == *path);
        here.map(|i| i.reference.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_at_the_end_of_a_name_counts_up() {
        let after = |name| next_name(name);
        assert_eq!(after("D0"), "D1");
        assert_eq!(after("D9"), "D10");
        assert_eq!(after("ADDR07"), "ADDR08");
        assert_eq!(after("3V3"), "3V4");
        assert_eq!(after("RESET"), "RESET");
        assert_eq!(after("N18446744073709551615"), "N18446744073709551615");
    }
}
