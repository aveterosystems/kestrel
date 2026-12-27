//! What is selected on a sheet and is neither one part nor one net: a label, a child sheet, or several things.

use ecad_edit::schematic::SheetItem;
use ecad_model::NetId;
use ecad_nets::{Item, property};
use ecad_parts::what_it_is;
use gpui::{AnyElement, Context, Window, prelude::*};

use super::several::Called;
use crate::{
    drafting::Word,
    panels::{properties::SOME, section::list_line},
    widgets::icons,
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// Something that is only on the schematic: a child sheet, a bus, or a symbol that is no part of the board.
    pub(super) fn drawn_properties(
        &mut self,
        it: (u32, ecad_nets::Item),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if let (at, Item::Symbol(n)) = it
            && let Some(list) = self.new_part_properties((at as usize, n), window, cx)
        {
            return list;
        }
        let (name, about, opens, nets) = self.sheet_thing_about(it);
        let open = opens.map(|i| {
            self.head_button("enter", "Open sheet", icons::action("enter", false))
                .on_click(cx.listener(move |this, _, _, cx| this.show_sheet(i, cx)))
        });
        let mut buttons: Vec<_> = open.into_iter().collect();
        let commands: &[_] = match it.1 {
            Item::Cell(..) => &[("delete", "Clear text")],
            _ => &[("rotate", "Rotate"), ("delete", "Delete")],
        };
        buttons.extend(self.head_commands(commands, cx));
        let mut out = vec![self.heading(name, about, buttons)];
        out.extend(self.drawn_sections(window, cx));
        if !nets.is_empty() {
            let row = self.row_height();
            let rows = nets.iter().take(SOME).map(|&n| {
                list_line(
                    ("carries", n.0 as usize),
                    self.design.net_marked(n),
                    "",
                    false,
                    row,
                    &self.theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Net(n), false, cx)))
            });
            let mut rows = vec![Self::wide_rows(rows.collect())];
            rows.extend(self.cut_short_note(nets.len()));
            out.push(self.section("Carries", nets.len().to_string(), rows, window, cx));
        }
        out
    }

    /// Several things, of which each kind can be changed together.
    pub(super) fn many_drawn_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let items = self.chosen_on_sheets();
        let is_cells = self.has_only_cells();
        let commands: &[_] = match is_cells {
            true => &[("delete", "Clear text")],
            false => &[("rotate", "Rotate"), ("mirror", "Mirror"), ("delete", "Delete")],
        };
        let buttons = self.head_commands(commands, cx);
        let heading = match self.symbols_called(&items) {
            Some(parts) => self.parts_heading(parts, buttons),
            None => self.heading(format!("{} selected", items.len()), in_words(&items), buttons),
        };
        let mut out = vec![heading];
        if !is_cells {
            out.extend(self.arrange_things(cx));
        }
        out.extend(self.drawn_sections(window, cx));
        let nets = self.nets_drawn();
        out.extend(self.class_and_colour(&nets, window, cx));
        out
    }

    /// The parts that symbols stand for. `None` unless there are several, and nothing else with them.
    fn symbols_called(&self, items: &[SheetItem]) -> Option<Vec<Called>> {
        let sheets = &self.design.schematic.sheets;
        let called = |&item: &SheetItem| {
            let Item::Symbol(n) = item.item else { return None };
            let symbol = sheets.get(item.sheet as usize)?.symbols.get(n as usize)?;
            // Power symbols are no parts.
            let reference = self
                .words_of(&Word::Reference, item)
                .filter(|name| !name.starts_with('#'))?;
            let said = property(&symbol.properties, "Description").unwrap_or_default();
            let what = what_it_is(&symbol.id, &reference, said);
            Some((reference, what))
        };
        let parts: Vec<_> = items.iter().map(called).collect::<Option<_>>()?;
        parts.iter().any(|part| part.0 != parts[0].0).then_some(parts)
    }

    /// The nets of the wires and labels that are selected, each of them once.
    fn nets_drawn(&self) -> Vec<NetId> {
        let Selection::Drawn(items) = &self.selection else {
            return vec![];
        };
        let wires = items
            .iter()
            .filter(|(_, item)| !matches!(item, Item::Symbol(_) | Item::Sheet(_)));
        let mut nets: Vec<NetId> = wires.flat_map(|it| self.sheet_thing_about(*it).3).collect();
        nets.sort_unstable();
        nets.dedup();
        nets
    }

    /// What can be changed about what is selected, kind by kind.
    fn drawn_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if let Some(about) = self.table_sections(window, cx) {
            return about;
        }
        let items = self.chosen_on_sheets();
        let of = |is: fn(&Item) -> bool| -> Vec<SheetItem> { items.iter().copied().filter(|i| is(&i.item)).collect() };
        let labels = of(|item| matches!(item, Item::Label(_) | Item::SheetPin(..)));
        let frames = of(|item| matches!(item, Item::Sheet(_)));
        let texts = of(|item| matches!(item, Item::Text(_)));
        let mut out: Vec<_> = self.fields_section(window, cx).into_iter().collect();
        // The one box for words is for labels if there are any, as it would change the texts with them.
        if !labels.is_empty() && texts.is_empty() {
            out.push(self.label_section(labels, window, cx));
        } else if !texts.is_empty() && labels.is_empty() {
            out.push(self.text_section(window, cx));
        }
        if !frames.is_empty() {
            out.extend(self.frame_section(&frames, window, cx));
        }
        if items.iter().all(|i| matches!(i.item, Item::Shape(_) | Item::Text(_))) {
            out.extend(self.looks_section(window, cx));
        }
        out.extend(self.picture_section(window, cx));
        out.extend(self.include_section(window, cx));
        out.extend(self.part_fabrication(None, window, cx));
        out
    }
}

/// How many of each kind there are.
fn in_words(items: &[SheetItem]) -> String {
    const KINDS: [&str; 11] = [
        "symbol",
        "wire",
        "label",
        "sheet",
        "sheet pin",
        "text",
        "drawing",
        "mark",
        "picture",
        "table",
        "cell",
    ];
    let mut counts = [0; KINDS.len()];
    for item in items {
        counts[match item.item {
            Item::Symbol(_) | Item::Pin(..) => 0,
            Item::Wire(_) => 1,
            Item::Label(_) => 2,
            Item::Sheet(_) => 3,
            Item::SheetPin(..) => 4,
            Item::Text(_) | Item::Field(..) => 5,
            Item::Shape(_) => 6,
            Item::Junction(_) | Item::NoConnect(_) | Item::BusEntry(_) => 7,
            Item::Picture(_) => 8,
            Item::Table(_) => 9,
            Item::Cell(..) => 10,
        }] += 1;
    }
    let some = KINDS.iter().zip(counts).filter(|(_, count)| *count > 0);
    let words = some.map(|(kind, count)| format!("{count} {kind}{}", if count == 1 { "" } else { "s" }));
    words.collect::<Vec<_>>().join(", ")
}
