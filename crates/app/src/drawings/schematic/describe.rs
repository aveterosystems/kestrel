//! What is said of a thing on a sheet: its name, and a line about it.

use std::collections::BTreeMap;

use ecad_edit::schematic::drawing_of;
use ecad_model::{NetId, ShapeKind};
use ecad_nets::{Item, Net, Owner, Page, pins, property, unescape};
use ecad_text::plain;

use crate::{
    checks::Kind,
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
        if let Some((finding, more)) = self.finding_under(item) {
            let more = if more > 0 {
                format!("\n{more} more")
            } else {
                String::new()
            };
            let advice = match finding.kind {
                Kind::Schematic(kind) => kind.advice(),
                Kind::Board(_) => "",
            };
            return Some(UnderPointer {
                name: finding.kind.title().to_owned(),
                about: format!("{}\n{advice}{more}", plain(&name)),
            });
        }
        let on = design_net(&self.design, self.sheet, item).map(|net| pins_by_sheet(&self.design, net));
        let about = if matches!(item, Item::Sheet(_)) {
            "Double-click to open".into()
        } else {
            let lines = [about, on.unwrap_or_default()];
            lines
                .into_iter()
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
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

/// The net something is on, unless it is a part, which can be on many.
fn design_net(design: &Design, at: usize, item: Item) -> Option<Net> {
    let is_on_one = !matches!(item, Item::Symbol(_) | Item::Field(..));
    design.nets.net(at, item).filter(|_| is_on_one)
}

/// How many pins of parts a net has on each sheet, in the order of the sheets.
fn pins_by_sheet(design: &Design, net: Net) -> String {
    /// The most sheets that are named.
    const MOST: usize = 4;
    let mut pins: BTreeMap<u32, usize> = BTreeMap::new();
    for &(sheet, item) in design.nets.items(net) {
        if let Item::Pin(symbol, _) = item
            && is_of_part(design, sheet as usize, symbol)
        {
            *pins.entry(sheet).or_default() += 1;
        }
    }
    let count = |(&sheet, &count): (&u32, &usize)| {
        let pins = if count == 1 { "pin" } else { "pins" };
        format!("{}: {count} {pins}", design.sheet_name(sheet as usize))
    };
    let words: Vec<String> = pins.iter().take(MOST).map(count).collect();
    match pins.len().saturating_sub(MOST) {
        0 => words.join(", "),
        1 => format!("{} and 1 more sheet", words.join(", ")),
        more => format!("{} and {more} more sheets", words.join(", ")),
    }
}

/// Whether a symbol is a part, and not one that only names a net.
fn is_of_part(design: &Design, at: usize, symbol: u32) -> bool {
    let page = Page::new(&design.schematic, at);
    let symbol = page.and_then(|page| Some((page, page.sheet().symbols.get(symbol as usize)?)));
    symbol.is_some_and(|(page, symbol)| !page.reference(symbol).starts_with('#'))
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
