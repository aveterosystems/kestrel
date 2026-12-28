//! The commands that make the diagram: what the first sheet showed of it before goes, labels become hierarchical ones,
//! the boxes get their places and pins, and then come the wires.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_edit::PageSetting;
use ecad_edit::schematic::{Command, New, Setting, SheetItem};
use ecad_model::*;
use ecad_nets::{Item, Page, Paper, unescape};

use super::boxes::{paint, put, texts_in};
use super::kinds::BlockKind;
use super::places::{COVER, Places, ROW, name_length};
use super::rows::{EndKey, Rows};
use super::signals::{Signals, goes_beyond};
use super::wires::{Bundle, Wires};
use crate::Error;
use crate::panels::found;
use crate::squares::{Cell, STEP, Way};
use crate::symbols::{SIZE, label_of, letters};
use crate::writing::{Written, title};

/// What stands above the diagram.
pub(super) const HEADING: &str = "Block diagram";
/// What the box of the cover says.
const COVER_SAYS: &str = "Title, key figures and list of sheets";
/// From the edge of a box to what it says.
const MARGIN: i32 = 1;

/// Everything that the first sheet is to show.
pub(super) struct Diagram<'a> {
    pub signals: &'a Signals,
    pub rows: &'a Rows,
    pub wires: &'a Wires,
    pub places: &'a Places,
    /// What sheets are for, by their names.
    pub kinds: &'a [(Arc<str>, BlockKind)],
    /// What each box says, with its lines broken.
    pub about: &'a [String],
    /// The place of the cover in the list of the first sheet.
    pub cover: Option<usize>,
}

/// Whether the first sheet is a block diagram already.
pub(super) fn is_drawn(schematic: &Schematic) -> bool {
    let top = &schematic.sheets[schematic.instances[0].sheet];
    top.texts.iter().any(|text| *text.text == *HEADING)
}

/// The size of the box of the cover.
pub(super) fn cover_size() -> (Nm, Nm) {
    let size = COVER.point();
    (size.x, size.y)
}

/// The look of what a box says.
pub(super) fn plain() -> TextStyle {
    letters(SIZE, HAlign::Left, VAlign::Top)
}

pub(super) fn draw(schematic: &Schematic, diagram: &Diagram) -> Result<Written, Error> {
    let mut written = Written::on(schematic);
    let sheet = schematic.instances[0].sheet as u32;
    clear(&mut written, sheet)?;
    let_labels_lead_up(&mut written, diagram.signals)?;
    if *schematic.sheets[sheet as usize].title.paper != *diagram.places.paper {
        written.run(Command::Page {
            sheets: vec![sheet],
            to: PageSetting::Paper(Paper::read(&diagram.places.paper)),
        })?;
    }
    for (one, area) in diagram.signals.boxes.iter().zip(&diagram.places.boxes) {
        put(&mut written, sheet, one.child, area.min, area.max - area.min)?;
        let name = &schematic.instances[one.instance].name;
        let kind = diagram.kinds.iter().find(|(sheet, _)| sheet.eq_ignore_ascii_case(name));
        if let Some((_, kind)) = kind {
            paint(&mut written, sheet, one.child, kind.colours())?;
        }
    }
    if let Some(cover) = diagram.cover {
        put(&mut written, sheet, cover, diagram.places.cover, COVER)?;
        paint(&mut written, sheet, cover, BlockKind::Other.colours())?;
    }
    let new = everything_new(diagram);
    written.run(Command::Add { sheet, new })?;
    Ok(written)
}

/// Takes away what a diagram is drawn with, and the frame that new sheets were put in. Pictures and drawings of
/// somebody's own stay.
fn clear(written: &mut Written, sheet: u32) -> Result<(), Error> {
    let schematic = written.schematic.clone();
    let Some(page) = Page::new(&schematic, 0) else {
        return Ok(());
    };
    let top = page.sheet();
    let all = |count: usize, item: fn(u32) -> Item| (0..count as u32).map(item);
    let mut items: Vec<Item> = all(top.wires.len(), Item::Wire)
        .chain(all(top.labels.len(), Item::Label))
        .chain(all(top.junctions.len(), Item::Junction))
        .chain(all(top.no_connects.len(), Item::NoConnect))
        .chain(all(top.bus_entries.len(), Item::BusEntry))
        .collect();
    for (n, child) in top.children.iter().enumerate() {
        items.extend((0..child.pins.len() as u32).map(|pin| Item::SheetPin(n as u32, pin)));
        items.extend(texts_in(top, n).map(|text| Item::Text(text as u32)));
    }
    let headings = top.texts.iter().enumerate().filter(|(_, text)| *text.text == *HEADING);
    items.extend(headings.map(|(n, _)| Item::Text(n as u32)));
    for panel in found(&page).panels {
        let holds_sheets = panel.items.iter().any(|item| matches!(item, Item::Sheet(_)));
        if holds_sheets {
            items.extend([Item::Shape(panel.frame as u32), Item::Text(panel.title as u32)]);
        }
    }
    items.sort_unstable();
    items.dedup();
    if items.is_empty() {
        return Ok(());
    }
    let items = items.into_iter().map(|item| SheetItem { sheet, item }).collect();
    written.run(Command::Delete { items })
}

/// Makes the labels of the signals hierarchical, which join the pins of the box of their sheet.
fn let_labels_lead_up(written: &mut Written, signals: &Signals) -> Result<(), Error> {
    let mut kinds: BTreeMap<(usize, Arc<str>), PortShape> = BTreeMap::new();
    for end in signals.all.iter().flat_map(|signal| &signal.ends) {
        let sheet = signals.boxes[end.on].sheet;
        // A sheet that is used twice has two ends for one label, which look alike.
        kinds.entry((sheet, end.name.clone())).or_insert(end.shape);
    }
    for ((sheet, name), shape) in kinds {
        let to = LabelKind::Hierarchical(shape);
        let labels = written.schematic.sheets[sheet].labels.iter().enumerate();
        let mine = labels.filter(|(_, label)| goes_beyond(label) && label.kind != to && unescape(&label.text) == *name);
        let items = mine.map(|(n, _)| SheetItem {
            sheet: sheet as u32,
            item: Item::Label(n as u32),
        });
        let items: Vec<SheetItem> = items.collect();
        if !items.is_empty() {
            written.run(Command::Set {
                items,
                to: Setting::Label(to),
            })?;
        }
    }
    Ok(())
}

fn everything_new(diagram: &Diagram) -> Vec<New> {
    let mut new = vec![New::Text(title(&HEADING.into(), diagram.places.heading.point()))];
    for (one, area) in diagram.places.boxes.iter().enumerate() {
        if !diagram.about[one].is_empty() {
            new.push(New::Text(about_text(&diagram.about[one], area.min)));
        }
    }
    if diagram.cover.is_some() {
        let (says, _) = in_lines(COVER_SAYS, COVER.x);
        new.push(New::Text(about_text(&says, diagram.places.cover)));
    }
    for (key, at) in &diagram.places.pins {
        let end = &diagram.signals.all[key.0].ends[key.1];
        let way = diagram.way(*key).back();
        new.push(New::SheetPin {
            child: diagram.signals.boxes[end.on].child as u32,
            pin: label_of(LabelKind::Hierarchical(end.shape), &end.name, at.point(), way),
        });
    }
    for bundle in &diagram.wires.bundles {
        diagram.wire(bundle, &mut new);
    }
    new
}

fn about_text(says: &str, corner: Cell) -> SchText {
    SchText {
        text: says.into(),
        at: (corner + Cell::new(MARGIN, MARGIN)).point(),
        angle: 0.0,
        style: plain(),
        visible: true,
        boxed: None,
        src: None,
    }
}

/// Breaks what a box says into lines that fit it, and says how many rows those take.
pub(super) fn in_lines(says: &str, wide: i32) -> (String, i32) {
    let says = says.split_whitespace().collect::<Vec<_>>().join(" ");
    if says.is_empty() {
        return (says, 1);
    }
    let broken = ecad_text::wrap(&says, &plain(), Nm::from(wide - 2 * MARGIN) * STEP);
    let lines = broken.lines().count() as i32;
    // A line takes 1.6 times the height of its letters, and one row is two of those.
    (broken, 1 + (lines * 8 / 5 + MARGIN + ROW - 1) / ROW)
}

impl Diagram<'_> {
    /// Which way a wire leaves the box of an end.
    fn way(&self, key: EndKey) -> Way {
        let on = self.signals.all[key.0].ends[key.1].on;
        if self.rows.pins[&key].channel == self.rows.column[on] {
            Way::Right
        } else {
            Way::Left
        }
    }

    fn wire(&self, bundle: &Bundle, new: &mut Vec<New>) {
        let wire = |path: Vec<Cell>| New::Wire {
            kind: WireKind::Wire,
            path: path.into_iter().map(Cell::point).collect(),
        };
        let at = |key: &EndKey| self.places.pins[key];
        let Some(first) = bundle.pins.first() else { return };
        let name = &self.signals.all[bundle.signal].name;
        if let Some(track) = bundle.track {
            let x = self.places.first_track[&bundle.channel] + 2 * track;
            let mut rows: Vec<i32> = bundle.pins.iter().map(|key| at(key).y).collect();
            rows.dedup();
            new.extend(
                rows.windows(2)
                    .map(|two| wire(vec![Cell::new(x, two[0]), Cell::new(x, two[1])])),
            );
            new.extend(
                bundle
                    .pins
                    .iter()
                    .map(|key| wire(vec![at(key), Cell::new(x, at(key).y)])),
            );
        } else if let Some(last) = bundle.pins.get(1) {
            new.push(wire(vec![at(first), at(last)]));
        } else if bundle.is_named {
            let end = at(first).step(self.way(*first), name_length(name));
            new.push(wire(vec![at(first), end]));
        }
        if bundle.is_named {
            let way = self.way(*first);
            new.push(New::Label(label_of(
                LabelKind::Local,
                name,
                at(first).step(way, 1).point(),
                way,
            )));
        }
    }
}
