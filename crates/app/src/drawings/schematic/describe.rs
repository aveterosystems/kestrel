//! What is said of a thing on a sheet: its name, and a line about it.

use ecad_model::NetId;
use ecad_nets::{Item, Owner, Page, pins, property, unescape};
use ecad_text::plain;

use crate::{
    design::names::{by_name, net_short},
    drawings::pointer::UnderPointer,
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn describe_on_sheet(&self, item: Item) -> Option<UnderPointer> {
        let (name, about) = self.sheet_thing_name(self.sheet, item)?;
        let about = if matches!(item, Item::Sheet(_)) {
            "Double-click to open".into()
        } else {
            about
        };
        Some(UnderPointer { name, about })
    }

    /// The name of what is on the schematic, and a line about it.
    fn sheet_thing_name(&self, at: usize, item: Item) -> Option<(String, String)> {
        let design = &self.design;
        let page = Page {
            nets: Some(&design.nets),
            ..Page::new(&design.schematic, at)?
        };
        let sheet = page.sheet();
        let net = || {
            let n = design
                .nets
                .net(at, item)
                .map_or(String::new(), |n| net_short(design.nets.name(n)));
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
                let name = name.map_or(String::new(), |n| format!(", {}", plain(&unescape(n))));
                (format!("{} pin {}{name}", page.full_reference(y), pin.number), net())
            }
            Item::Sheet(i) => {
                let c = sheet.children.get(i as usize)?;
                (c.name.to_string(), c.file.to_string())
            }
            Item::NoConnect(_) => ("Not connected".into(), "On purpose".into()),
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

    /// The name of something selected that is only on the schematic, a line about it, the sheet it opens and the nets
    /// it carries.
    pub(crate) fn sheet_thing_about(&self, (at, item): (u32, Item)) -> (String, String, Option<usize>, Vec<NetId>) {
        let (d, at) = (&self.design, at as usize);
        let (name, about) = self.sheet_thing_name(at, item).unwrap_or_default();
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
