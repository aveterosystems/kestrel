//! The things on the sheets that commands work on, and what to call them.

use std::sync::Arc;

use ecad_edit::schematic::{SheetItem, drawing_of, text_in_box};
use ecad_model::{Point, Rect, Schematic, Sheet, WireKind};
use ecad_nets::{Item, Page, whole_wire};
use ecad_text::plain;

use crate::{
    drawings::schematic::thing_name,
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// What is selected on the sheets, by its numbers there. For a part that was selected elsewhere that is its
    /// symbols, and for a drawing the first of its lines, as commands work on it as a whole.
    pub(crate) fn chosen_on_sheets(&self) -> Vec<SheetItem> {
        self.each_once(self.things_of(&self.selection))
    }

    /// These things with each drawing once, by the first of its lines, and each text box without its outline.
    pub(super) fn each_once(&self, mut things: Vec<SheetItem>) -> Vec<SheetItem> {
        let sheets = &self.design.schematic.sheets;
        let is_other_text = |thing: &SheetItem| self.or_boxed_text(thing.sheet, thing.item) != thing.item;
        things.retain(|thing| {
            let is_first = lines_with(sheets, *thing).first().is_none_or(|first| first == thing);
            is_first && !is_other_text(thing)
        });
        things
    }

    /// The same of any selection.
    pub(crate) fn things_of(&self, selection: &Selection) -> Vec<SheetItem> {
        let on = |&(at, item): &(u32, Item)| {
            let sheet = self.design.schematic.instances.get(at as usize)?.sheet as u32;
            // Sheets hold their symbols whole.
            let item = if let Item::Pin(n, _) = item {
                Item::Symbol(n)
            } else {
                self.or_boxed_text(sheet, item)
            };
            Some(SheetItem { sheet, item })
        };
        let mut chosen: Vec<SheetItem> = match selection {
            Selection::Drawn(list) => list.iter().filter_map(on).collect(),
            Selection::Parts(parts) => {
                let facts = &self.design.facts;
                let references = parts.iter().filter_map(|&p| self.design.board.footprints.get(p));
                let symbols = references.flat_map(|f| {
                    let uses = facts.symbols.get(f.reference()).into_iter().flatten();
                    uses.filter(|&&at| self.is_still(f.reference(), at))
                        .filter_map(|&(at, n)| on(&(at as u32, Item::Symbol(n))))
                });
                symbols.collect()
            }
            _ => vec![],
        };
        chosen.sort_unstable();
        chosen.dedup();
        chosen
    }

    /// Whether these are all the pieces of one wire, and nothing else.
    fn is_one_wire(&self, things: &[SheetItem]) -> bool {
        let Some(&SheetItem {
            sheet,
            item: Item::Wire(first),
        }) = things.first()
        else {
            return false;
        };
        let at = (self.design.schematic.instances.iter()).position(|i| i.sheet as u32 == sheet);
        let page = at.and_then(|at| Page::new(&self.design.schematic, at));
        let pieces = page.map_or(vec![], |page| whole_wire(page, first)).into_iter();
        let pieces: Vec<_> = pieces
            .map(|n| SheetItem {
                sheet,
                item: Item::Wire(n),
            })
            .collect();
        pieces == things
    }

    /// A piece of the wire that is selected, if that is all that is.
    pub(crate) fn selected_wire(&self) -> Option<(u32, Item)> {
        let Selection::Drawn(list) = &self.selection else {
            return None;
        };
        list.first()
            .copied()
            .filter(|_| self.is_one_wire(&self.chosen_on_sheets()))
    }

    /// The first line of the drawing that is selected, if that is all that is.
    pub(crate) fn selected_drawing(&self) -> Option<SheetItem> {
        match self.chosen_on_sheets()[..] {
            [one] if matches!(one.item, Item::Shape(_)) => Some(one),
            _ => None,
        }
    }

    /// These things as a selection, on the sheet on show if it is theirs. Drawings are selected with all their lines.
    pub(crate) fn selection_of(&self, items: &[SheetItem]) -> Selection {
        let instances = &self.design.schematic.instances;
        let is_on = |at: usize, sheet: u32| instances.get(at).is_some_and(|i| i.sheet as u32 == sheet);
        let place = |item: &SheetItem| {
            let at = std::iter::once(self.sheet).chain(0..instances.len());
            Some((at.into_iter().find(|&at| is_on(at, item.sheet))? as u32, item.item))
        };
        let whole = |item: &SheetItem| match lines_with(&self.design.schematic.sheets, *item) {
            lines if lines.is_empty() => vec![SheetItem {
                sheet: item.sheet,
                item: self.or_boxed_text(item.sheet, item.item),
            }],
            lines => lines,
        };
        Selection::on_sheets(items.iter().flat_map(whole).filter_map(|item| place(&item)).collect())
    }

    /// The text of the box that a shape draws, which stands for both. Anything else is itself.
    pub(crate) fn or_boxed_text(&self, sheet: u32, item: Item) -> Item {
        let sheet = self.design.schematic.sheets.get(sheet as usize);
        match (item, sheet) {
            (Item::Shape(n), Some(sheet)) => text_in_box(sheet, n).map_or(item, Item::Text),
            _ => item,
        }
    }

    /// Whether a symbol goes by a reference. After an edit another may be in its place until the rest has caught up.
    fn is_still(&self, reference: &str, (at, n): (usize, u32)) -> bool {
        Page::new(&self.design.schematic, at).is_some_and(|page| {
            let symbol = page.sheet().symbols.get(n as usize);
            symbol.is_some_and(|symbol| page.reference(symbol) == reference)
        })
    }

    /// The part of the design that a symbol stands for.
    pub(super) fn part_of_symbol(&self, thing: SheetItem) -> Option<usize> {
        let Item::Symbol(n) = thing.item else { return None };
        let sheet = self.design.schematic.sheets.get(thing.sheet as usize)?;
        let mut names = sheet.symbols.get(n as usize)?.instances.iter();
        names.find_map(|i| self.design.facts.part_of.get(&i.reference)).copied()
    }

    /// What to call one thing in the middle of a sentence: "R1", "GND" or "the wire".
    pub(super) fn call(&self, thing: SheetItem) -> String {
        let instances = &self.design.schematic.instances;
        let is_its = |at: &usize| instances.get(*at).is_some_and(|i| i.sheet as u32 == thing.sheet);
        let at = Some(self.sheet)
            .filter(is_its)
            .or_else(|| (0..instances.len()).find(is_its));
        let kind = match thing.item {
            Item::Wire(n) => {
                let sheet = &self.design.schematic.sheets[thing.sheet as usize];
                let is_bus = sheet.wires.get(n as usize).is_some_and(|w| w.kind == WireKind::Bus);
                if is_bus { "the bus" } else { "the wire" }
            }
            Item::Junction(_) => "the junction",
            Item::NoConnect(_) => "the no-connect mark",
            Item::BusEntry(_) => "the bus entry",
            Item::Shape(_) => "the drawing",
            Item::Picture(_) => "the picture",
            Item::Table(_) => "the table",
            Item::Cell(..) => "the cell",
            Item::Text(_) | Item::Field(..) => "the text",
            Item::SheetPin(..) => "the sheet pin",
            Item::Label(n) => {
                let page = at.and_then(|at| Page::new(&self.design.schematic, at));
                let label = page.and_then(|page| page.sheet().labels.get(n as usize));
                return label.map_or("the label".into(), |l| format!("the label {}", plain(&l.text)));
            }
            Item::Symbol(_) | Item::Pin(..) | Item::Sheet(_) => {
                let name = at.and_then(|at| thing_name(&self.design, at, thing.item));
                return name.map_or("it".into(), |(name, _)| plain(&name));
            }
        };
        kind.to_owned()
    }

    /// The same for several.
    pub(super) fn call_all(&self, things: &[SheetItem]) -> String {
        match things {
            [one] => self.call(*one),
            [first, ..] if self.is_one_wire(things) => self.call(*first),
            many => format!("{} things", many.len()),
        }
    }
}

/// The box round the places of things, some of which are seen so far from theirs. The middle of it is what they turn
/// about.
pub(super) fn places(schematic: &Schematic, items: &[SheetItem], displaced: &[(SheetItem, Point)]) -> Rect {
    let mut around = Rect::EMPTY;
    for item in items {
        let by = displaced
            .iter()
            .find(|one| one.0 == *item)
            .map_or(Point::ZERO, |one| one.1);
        add_places(schematic, *item, &mut |p| around.add(p + by));
    }
    around
}

/// All lines of the drawing that something is part of. None for what is no drawing.
fn lines_with(sheets: &[Arc<Sheet>], SheetItem { sheet, item }: SheetItem) -> Vec<SheetItem> {
    let (Item::Shape(n), Some(on)) = (item, sheets.get(sheet as usize)) else {
        return vec![];
    };
    let line = |n| SheetItem {
        sheet,
        item: Item::Shape(n),
    };
    drawing_of(on, n).into_iter().map(line).collect()
}

fn add_places(schematic: &Schematic, SheetItem { sheet, item }: SheetItem, add: &mut dyn FnMut(Point)) -> Option<()> {
    let sheet = schematic.sheets.get(sheet as usize)?;
    match item {
        Item::Symbol(n) | Item::Pin(n, _) => add(sheet.symbols.get(n as usize)?.place.at),
        Item::Field(n, k) => add(sheet.symbols.get(n as usize)?.properties.get(k as usize)?.text.at),
        Item::Wire(n) => {
            let wire = sheet.wires.get(n as usize)?;
            [wire.start, wire.end].into_iter().for_each(add);
        }
        Item::Junction(n) => add(sheet.junctions.get(n as usize)?.at),
        Item::NoConnect(n) => add(*sheet.no_connects.get(n as usize)?),
        Item::BusEntry(n) => {
            let (from, to) = *sheet.bus_entries.get(n as usize)?;
            [from, to].into_iter().for_each(add);
        }
        Item::Label(n) => add(sheet.labels.get(n as usize)?.at),
        Item::Sheet(n) => {
            let child = sheet.children.get(n as usize)?;
            let far = child.at + Point::new(child.size.0, child.size.1);
            [child.at, far].into_iter().for_each(add);
        }
        Item::SheetPin(n, k) => add(sheet.children.get(n as usize)?.pins.get(k as usize)?.at),
        Item::Shape(n) => {
            let lines = drawing_of(sheet, n);
            let own = if lines.is_empty() { &[n][..] } else { &lines };
            for &n in own {
                sheet.shapes.get(n as usize)?.kind.clone().each_point(|p| add(*p));
            }
        }
        Item::Text(n) => add(sheet.texts.get(n as usize)?.at),
        Item::Picture(n) => add(sheet.pictures.get(n as usize)?.at),
        Item::Table(n) | Item::Cell(n, _) => {
            let area = sheet.tables.get(n as usize)?.area();
            [area.min, area.max].into_iter().for_each(add);
        }
    }
    Some(())
}
