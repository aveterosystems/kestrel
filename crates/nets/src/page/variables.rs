//! Text variables, `${VALUE}`, and what they stand for.

use std::borrow::Cow;

use ecad_model::*;
use ecad_text::{evaluate, unescape};

use super::{Owner, Page};
use crate::Item;
use crate::symbol::{pins, property, unit_letters};

impl<'a> Page<'a> {
    /// The text as it is drawn: variables filled in, sums worked out, and escaped characters as themselves.
    /// Names nobody knows stay as written.
    pub fn shown(&self, owner: Owner, text: &'a str) -> Cow<'a, str> {
        if !text.contains('{') {
            return text.into();
        }
        let mut out = unescape(text);
        // One variable can hold another, but a circle of them has to end.
        for _ in 0..8 {
            let mut next = String::new();
            let mut rest = out.as_str();
            while let Some(start) = rest.find("${") {
                next.push_str(&rest[..start]);
                rest = &rest[start..];
                // Names that keep filling in more names must not fill the memory too.
                let Some(end) = rest.find('}').filter(|_| next.len() < 1 << 16) else {
                    break;
                };
                match self.variable(owner, &rest[2..end], 0) {
                    Some(v) => next.push_str(&unescape(&v)),
                    None => next.push_str(&rest[..=end]),
                }
                rest = &rest[end + 1..];
            }
            next.push_str(rest);
            let next = evaluate(&next);
            if next == out {
                break;
            }
            out = next;
        }
        out.into()
    }

    // shortcut: simulation results and net classes stay as written, fill them in once the model carries them.
    fn variable(&self, owner: Owner, name: &str, depth: u32) -> Option<String> {
        if depth > 4 {
            return None;
        }
        if let Some((who, rest)) = name.split_once(':')
            && let Some(found) = self.elsewhere(who, rest, depth)
        {
            return Some(found);
        }
        let found = match owner {
            Owner::Sheet => None,
            Owner::Symbol(i) => self.of_symbol(self.sheet().symbols.get(i)?, i, name),
            Owner::Label(i) => self.of_label(self.sheet().labels.get(i)?, i, name),
            Owner::Child(i) => self.of_child(self.sheet().children.get(i)?, name, depth),
        };
        found
            .or_else(|| self.of_sheet_fields(name))
            .or_else(|| self.of_sheet(name))
    }

    /// `${R1:VALUE}`, by reference or by uuid.
    fn elsewhere(&self, who: &str, name: &str, depth: u32) -> Option<String> {
        let uuid = who.rsplit('/').next().unwrap_or(who);
        (0..self.schematic.instances.len()).find_map(|instance| {
            let page = Page {
                nets: self.nets,
                ..Page::new(self.schematic, instance)?
            };
            let mut symbols = page.sheet().symbols.iter();
            let index =
                symbols.position(|s| *s.uuid == *uuid || page.reference(s) == who || page.full_reference(s) == who)?;
            page.variable(Owner::Symbol(index), name, depth + 1)
        })
    }

    /// A field of this sheet or of one above it, the nearest first.
    fn of_sheet_fields(&self, name: &str) -> Option<String> {
        let mut path = &*self.place().path;
        while let Some((above, uuid)) = path.rsplit_once('/') {
            if let Some(place) = self.schematic.instances.iter().find(|i| *i.path == *above) {
                let children = &self.schematic.sheets.get(place.sheet)?.children;
                let child = children.iter().find(|c| *c.uuid == *uuid);
                if let Some(value) = child.and_then(|c| property(&c.properties, name)) {
                    return Some(value.to_owned());
                }
            }
            path = above;
        }
        None
    }

    fn of_sheet(&self, name: &str) -> Option<String> {
        let t = &self.sheet().title;
        let comment = name.strip_prefix("COMMENT").and_then(|n| n.parse::<usize>().ok());
        let file = self.schematic.sheets.first().map_or("", |s| &s.file);
        let stem = file.rsplit('/').next().unwrap_or(file);
        Some(match name {
            "#" => self.place().page.to_string(),
            "##" => self.schematic.instances.len().to_string(),
            "SHEETPATH" => self.path(),
            "SHEETNAME" => self.place().name.to_string(),
            "FILENAME" => stem.to_owned(),
            "PROJECTNAME" => stem.trim_end_matches(".kicad_sch").to_owned(),
            "TITLE" => t.title.to_string(),
            "ISSUE_DATE" => t.date.to_string(),
            "REVISION" => t.revision.to_string(),
            "COMPANY" => t.company.to_string(),
            "PAPER" => t.paper.to_string(),
            _ => {
                let comment = comment.and_then(|n| t.comments.get(n.checked_sub(1)?));
                comment.or_else(|| self.schematic.variables.get(name))?.to_string()
            }
        })
    }

    fn of_label(&self, label: &Label, index: usize, name: &str) -> Option<String> {
        match (name, label.kind) {
            ("CONNECTION_TYPE", LabelKind::Global(shape) | LabelKind::Hierarchical(shape)) => Some(
                match shape {
                    PortShape::Input => "Input",
                    PortShape::Output => "Output",
                    PortShape::Bidirectional => "Bidirectional",
                    PortShape::TriState => "Tri-State",
                    PortShape::Passive => "Passive",
                }
                .into(),
            ),
            ("NET_NAME" | "SHORT_NET_NAME", _) => self.net_name(Item::Label(index as u32), name),
            _ => {
                let own = label.properties.iter().find(|p| *p.name == *name);
                own.map(|p| p.text.text.to_string())
            }
        }
    }

    /// What a child sheet does not know itself, its contents may.
    fn of_child(&self, child: &ChildSheet, name: &str, depth: u32) -> Option<String> {
        let own = match name {
            "SHEETNAME" => Some(&*child.name),
            "SHEETFILE" => Some(&*child.file),
            _ => property(&child.properties, name),
        };
        own.map(str::to_owned).or_else(|| {
            let path = format!("{}/{}", self.place().path, child.uuid);
            let instance = self.schematic.instances.iter().position(|i| *i.path == *path)?;
            Self { instance, ..*self }.variable(Owner::Sheet, name, depth + 1)
        })
    }

    fn of_symbol(&self, s: &'a Symbol, index: usize, name: &str) -> Option<String> {
        let is = |n: &str| name.eq_ignore_ascii_case(n);
        if is("Reference") {
            return Some(self.full_reference(s));
        }
        if let Some(p) = s.properties.iter().find(|p| is(&p.name)) {
            // A field that only asks for itself says nothing.
            let itself = p
                .text
                .text
                .replace(' ', "")
                .eq_ignore_ascii_case(&format!("${{{}}}", p.name));
            return (!itself).then(|| p.text.text.to_string());
        }
        let (library, short) = s.id.split_once(':').unwrap_or(("", &s.id));
        let footprint = property(&s.properties, "Footprint").unwrap_or("");
        let footprint = footprint.split_once(':').unwrap_or((footprint, ""));
        let flag = |on: bool, text: &str| if on { text.to_owned() } else { String::new() };
        Some(match name {
            "UNIT" => unit_letters(self.unit(s)),
            "SHORT_REFERENCE" => self.reference(s).to_owned(),
            "SYMBOL_LIBRARY" => library.to_owned(),
            "SYMBOL_NAME" => short.to_owned(),
            "FOOTPRINT_LIBRARY" => footprint.0.to_owned(),
            "FOOTPRINT_NAME" => footprint.1.to_owned(),
            "EXCLUDE_FROM_BOM" => flag(!s.in_bom, "Excluded from BOM"),
            "EXCLUDE_FROM_BOARD" => flag(!s.on_board, "Excluded from board"),
            "DNP" => flag(s.do_not_fit, "DNP"),
            _ if [
                "SIM.DEVICE",
                "SIM.TYPE",
                "SIM.PINS",
                "SIM.PARAMS",
                "SIM.LIBRARY",
                "SIM.NAME",
            ]
            .iter()
            .any(|n| is(n)) =>
            {
                String::new()
            }
            _ => return self.of_pin(s, index, name),
        })
    }

    /// `PIN_NAME(3)`, by the number of a pin.
    fn of_pin(&self, s: &'a Symbol, index: usize, name: &str) -> Option<String> {
        let (what, number) = name.strip_suffix(')')?.split_once('(')?;
        let mut pins = pins(self.sheet(), s, self.unit(s)).enumerate();
        let (pin, def) = pins.find(|(_, p)| *p.number == *number)?;
        match what {
            "PIN_NAME" => Some(def.name.to_string()),
            "NET_NAME" | "SHORT_NET_NAME" => self.net_name(Item::Pin(index as u32, pin as u32), what),
            _ => None,
        }
    }

    fn net_name(&self, item: Item, what: &str) -> Option<String> {
        let nets = self.nets?;
        let name = nets.net(self.instance, item).map_or("", |n| nets.name(n));
        Some(match what {
            "NET_NAME" => name.to_owned(),
            _ if name.starts_with("unconnected-") => "NC".into(),
            _ => name.rsplit('/').next().unwrap_or("").to_owned(),
        })
    }
}
