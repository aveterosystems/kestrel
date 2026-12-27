//! What is said of a thing on a sheet: its name, and a line about it.

use ecad_edit::schematic::drawing_of;
use ecad_model::{NetId, ShapeKind};
use ecad_nets::{Item, Owner, Page, pins, property, unescape};
use ecad_text::plain;

use crate::{
    design::{
        Design,
        names::{by_name, net_marked},
    },
    drawings::pointer::UnderPointer,
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn describe_on_sheet(&self, item: Item) -> Option<UnderPointer> {
        let (name, about) = thing_name(&self.design, self.sheet, item)?;
        let about = if matches!(item, Item::Sheet(_)) {
            "Double-click to open".into()
        } else {
            about
        };
        Some(UnderPointer {
            name: plain(&name),
            about: plain(&about),
        })
    }

    /// The name of something selected that is only on the schematic, a line about it, the sheet it opens and the nets
    /// it carries.
    pub(crate) fn sheet_thing_about(&self, (at, item): (u32, Item)) -> (String, String, Option<usize>, Vec<NetId>) {
        let (d, at) = (&self.design, at as usize);
        let (name, about) = thing_name(d, at, item).unwrap_or_default();
        let opens = if let Item::Sheet(i) = item {
            d.child(at, i)
        } else {
            None
        };
        let carries = d.nets.net(at, item).map_or(&[][..], |n| d.nets.members(n));
        let mut nets: Vec<NetId> = carries
            .iter()
            .filter_map(|n| d.facts.net_of.get(n.0 as usize).copied())
            .filter(|n| *n != NetId::NONE)
            .collect();
        nets.sort_by(|a, b| by_name(&d.net_name(*a), &d.net_name(*b)));
        (name, about, opens, nets)
    }
}

/// The name of what is on the schematic, and a line about it, both with KiCad's marks.
pub(crate) fn thing_name(design: &Design, at: usize, item: Item) -> Option<(String, String)> {
    let page = Page {
        nets: Some(&design.nets),
        ..Page::new(&design.schematic, at)?
    };
    let sheet = page.sheet();
    let net = || {
        let n = design
            .nets
            .net(at, item)
            .map_or(String::new(), |n| net_marked(design.nets.name(n)));
        if n.is_empty() { "No net name".to_owned() } else { n }
    };
    Some(match item {
        Item::Symbol(i) | Item::Field(i, _) => {
            let y = sheet.symbols.get(i as usize)?;
            let value = property(&y.properties, "Value").unwrap_or("");
            let value = page.shown(Owner::Symbol(i as usize), value).into_owned();
            if page.reference(y).starts_with('#') {
                (value, String::new())
            } else {
                (page.full_reference(y), value)
            }
        }
        Item::Pin(i, k) => {
            let y = sheet.symbols.get(i as usize)?;
            if page.reference(y).starts_with('#') {
                return Some((net(), String::new()));
            }
            let pin = pins(sheet, y, page.unit(y)).nth(k as usize)?;
            let name = Some(&*pin.name).filter(|n| !matches!(*n, "" | "~"));
            let name = name.map_or(String::new(), |n| format!(", {}", unescape(n)));
            (format!("{} pin {}{name}", page.full_reference(y), pin.number), net())
        }
        Item::Sheet(i) => {
            let c = sheet.children.get(i as usize)?;
            (c.name.to_string(), c.file.to_string())
        }
        Item::Shape(n) => {
            let name = match sheet.shapes.get(n as usize)?.kind {
                ShapeKind::Line { .. } if drawing_of(sheet, n).len() > 1 => "Lines",
                ShapeKind::Line { .. } => "Line",
                ShapeKind::Arc(_) => "Arc",
                ShapeKind::Circle { .. } => "Circle",
                ShapeKind::Rect { .. } => "Rectangle",
                ShapeKind::Polygon(_) => "Polygon",
                ShapeKind::Bezier(_) => "Curve",
            };
            (name.into(), String::new())
        }
        Item::Text(n) => {
            let is_boxed = sheet.texts.get(n as usize)?.boxed.is_some();
            (if is_boxed { "Text box" } else { "Text" }.into(), String::new())
        }
        Item::Picture(_) => ("Picture".into(), String::new()),
        Item::Table(n) => {
            let table = sheet.tables.get(n as usize)?;
            let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
            let (rows, columns) = (count(table.rows.len(), "row"), count(table.columns.len(), "column"));
            ("Table".into(), format!("{rows}, {columns}"))
        }
        Item::Cell(n, k) => {
            let (row, column) = sheet.tables.get(n as usize)?.place_of(k as usize);
            ("Cell".into(), format!("Row {}, column {}", row + 1, column + 1))
        }
        Item::NoConnect(_) => ("Not connected".into(), "Marked no-connect".into()),
        _ => {
            let carries = design.nets.net(at, item).map_or(0, |n| design.nets.members(n).len());
            let about = if carries > 0 {
                format!("Bus, {carries} nets")
            } else {
                String::new()
            };
            (net(), about)
        }
    })
}
