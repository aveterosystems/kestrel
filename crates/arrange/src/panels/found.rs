//! Which panels a sheet has, and what is in each.

use std::collections::BTreeSet;

use ecad_edit::schematic::SheetItem;
use ecad_model::*;
use ecad_nets::{Item, Page};

use super::{Cell, NOTE_AT, Panel, TITLE_AT, is_title, size};
use crate::layout::{body_rooms, field_rooms, shape_rooms};
use crate::squares::Area;
use crate::symbols::{SIZE, extent, label_room};

/// The panels of a sheet.
#[derive(Clone, Debug, Default)]
pub(crate) struct Found {
    pub panels: Vec<Panel>,
    /// What stands in no frame or in several, and what is locked. Then the panels can't be moved about freely.
    pub loose: Vec<Item>,
}

impl Found {
    /// The panel that a symbol is in, by its place on the sheet.
    pub fn of(&self, symbol: usize) -> Option<&Panel> {
        self.panels
            .iter()
            .find(|panel| panel.items.contains(&Item::Symbol(symbol as u32)))
    }

    /// Whether the panels can all be moved, as everything on the sheet is in one of them.
    pub fn is_whole(&self) -> bool {
        self.loose.is_empty()
    }
}

/// The frames of blocks that have nothing in them, with their titles and notes.
pub fn empty_blocks(schematic: &Schematic, sheet: u32) -> Vec<SheetItem> {
    let instance = schematic.instances.iter().position(|i| i.sheet == sheet as usize);
    let Some(page) = instance.and_then(|instance| Page::new(schematic, instance)) else {
        return Vec::new();
    };
    let panels = found(&page).panels.into_iter().filter(|panel| panel.items.is_empty());
    let items = panels.flat_map(|panel| {
        let texts = [Some(panel.title), panel.note].into_iter().flatten();
        let texts = texts.map(|n| Item::Text(n as u32));
        texts.chain([Item::Shape(panel.frame as u32)])
    });
    items.map(|item| SheetItem { sheet, item }).collect()
}

/// The panels of a sheet, in the order of its texts.
pub(crate) fn found(page: &Page) -> Found {
    let sheet = page.sheet();
    let mut panels: Vec<Panel> = frames(sheet);
    // Two blocks of one name couldn't be told apart.
    let names: BTreeSet<_> = panels.iter().map(|panel| &panel.name).collect();
    if names.len() < panels.len() {
        panels.clear();
    }
    let own: BTreeSet<Item> = panels
        .iter()
        .flat_map(|panel| {
            let note = panel.note.map(|n| Item::Text(n as u32));
            [Item::Shape(panel.frame as u32), Item::Text(panel.title as u32)]
                .into_iter()
                .chain(note)
        })
        .collect();
    let mut loose: Vec<Item> = Vec::new();
    for (item, room) in rooms(page) {
        if own.contains(&item) {
            continue;
        }
        let mut here = panels.iter_mut().filter(|panel| frame_of(panel.area).intersects(&room));
        match (here.next(), here.next()) {
            (Some(panel), None) if holds(frame_of(panel.area), room) => {
                panel.items.push(item);
                panel.content = panel.content.union(Area::under(room));
            }
            _ => loose.push(item),
        }
    }
    if !sheet.locked.is_empty() {
        loose.extend(own);
    }
    for panel in panels.iter_mut().filter(|panel| panel.content.is_empty()) {
        let middle = Cell::new(
            panel.area.min.x.midpoint(panel.area.max.x),
            panel.area.min.y.midpoint(panel.area.max.y),
        );
        panel.content = Area {
            min: middle,
            max: middle,
        };
    }
    Found { panels, loose }
}

fn frame_of(area: Area) -> Rect {
    Rect::around([area.min.point(), area.max.point()])
}

fn holds(frame: Rect, room: Rect) -> bool {
    frame.min.x <= room.min.x && frame.min.y <= room.min.y && frame.max.x >= room.max.x && frame.max.y >= room.max.y
}

/// The rectangles with a title right where ours have it.
fn frames(sheet: &Sheet) -> Vec<Panel> {
    let titles = sheet.texts.iter().enumerate().filter(|(_, text)| is_title(text));
    let panel = |(title, text): (usize, &SchText)| {
        let (frame, area) = sheet.shapes.iter().enumerate().find_map(|(n, shape)| {
            let ShapeKind::Rect { a, b, radius: 0 } = shape.kind else {
                return None;
            };
            let area = Area::around([Cell::at(a)?, Cell::at(b)?]);
            ((area.min + TITLE_AT).point() == text.at).then_some((n, area))
        })?;
        let note_at = (Cell::new(area.min.x, area.max.y) + NOTE_AT).point();
        let is_note =
            |text: &SchText| text.at == note_at && text.style.size.1 == SIZE && text.style.v == VAlign::Bottom;
        let note = sheet.texts.iter().position(|text| is_note(text) && !is_title(text));
        Some(Panel {
            name: text.text.clone(),
            frame,
            title,
            note,
            items: Vec::new(),
            content: Area::EMPTY,
            area,
            title_wide: size(text).x,
            note_size: note.map_or(Cell::default(), |n| size(&sheet.texts[n])),
        })
    };
    titles.filter_map(panel).collect()
}

/// Everything on a sheet with the room that it takes.
pub(super) fn rooms(page: &Page) -> Vec<(Item, Rect)> {
    let sheet = page.sheet();
    let whole = |rooms: Vec<Rect>| rooms.into_iter().fold(Rect::EMPTY, Rect::union);
    let mut all: Vec<(Item, Rect)> = Vec::new();
    let mut add = |item: fn(u32) -> Item, rooms: Vec<Rect>| {
        all.extend(rooms.into_iter().enumerate().map(|(n, room)| (item(n as u32), room)));
    };
    let symbol = |symbol: &Symbol| {
        let place = Rect::around([symbol.place.at]);
        whole(
            body_rooms(page, symbol)
                .into_iter()
                .chain(field_rooms(symbol))
                .chain([place])
                .collect(),
        )
    };
    add(Item::Symbol, sheet.symbols.iter().map(symbol).collect());
    add(
        Item::Wire,
        sheet.wires.iter().map(|w| Rect::around([w.start, w.end])).collect(),
    );
    add(
        Item::Junction,
        sheet.junctions.iter().map(|j| Rect::around([j.at])).collect(),
    );
    add(
        Item::NoConnect,
        sheet
            .no_connects
            .iter()
            .map(|&at| Rect::around([at]).grown(MM / 2))
            .collect(),
    );
    add(
        Item::BusEntry,
        sheet.bus_entries.iter().map(|e| Rect::around([e.0, e.1])).collect(),
    );
    add(Item::Label, sheet.labels.iter().map(label_room).collect());
    let child = |child: &ChildSheet| Rect::around([child.at, child.at + Point::new(child.size.0, child.size.1)]);
    add(
        Item::Sheet,
        sheet.children.iter().map(|one| child(one).grown(2 * SIZE)).collect(),
    );
    add(
        Item::Shape,
        sheet
            .shapes
            .iter()
            .map(|shape| whole(shape_rooms(&shape.kind)))
            .collect(),
    );
    let text = |text: &SchText| match text.boxed {
        Some((w, h)) => Rect::around([text.at, text.at + Point::new(w, h)]),
        None => extent(&text.text, text.at, text.angle, &text.style),
    };
    add(Item::Text, sheet.texts.iter().map(text).collect());
    add(Item::Picture, sheet.pictures.iter().map(Picture::area).collect());
    add(Item::Table, sheet.tables.iter().map(Table::area).collect());
    all
}
