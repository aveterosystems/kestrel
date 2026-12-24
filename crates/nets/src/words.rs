//! References, units and text variables, which differ from one use of a sheet to the next.

use std::borrow::Cow;

use ecad_model::*;

use crate::bus::unescape;
use crate::{Item, Nets};

/// The pins a symbol shows with this unit. The number of a pin is its place in this list.
pub fn pins<'a>(sheet: &'a Sheet, symbol: &'a Symbol, unit: u32) -> impl Iterator<Item = &'a PinDef> {
    bodies(sheet, symbol, unit).flat_map(|u| &u.pins)
}

/// The drawings that make up a symbol with this unit.
pub fn bodies<'a>(sheet: &'a Sheet, symbol: &'a Symbol, unit: u32) -> impl Iterator<Item = &'a UnitDef> {
    let def = symbol.def.and_then(|d| sheet.library.get(d));
    let units = def.map_or(&[][..], |d| &d.units);
    units
        .iter()
        .filter(move |u| [0, unit].contains(&u.unit) && [0, symbol.body].contains(&u.body))
}

/// Pads that share one pin, `[1-3,5]`, each on its own. `None` when it is an ordinary number.
///
/// Ported from KiCad: common/string_utils.cpp, ExpandStackedPinNotation.
/// Copyright The KiCad Developers, see AUTHORS.txt for contributors.
pub fn stacked(number: &str) -> Option<Vec<String>> {
    let inner = number.strip_prefix('[')?.strip_suffix(']')?;
    let mut all = vec![];
    for part in inner.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let Some((from, to)) = part.split_once('-') else {
            all.push(part.to_owned());
            continue;
        };
        let split = |s: &str| -> Option<(String, u32)> {
            let s = s.trim();
            let name = s.trim_end_matches(|c: char| c.is_ascii_digit());
            Some((name.to_owned(), s[name.len()..].parse().ok()?))
        };
        let ((a, from), (b, to)) = (split(from)?, split(to)?);
        // A damaged file must not fill the memory.
        if a != b || from > to || to - from > 1 << 16 {
            return None;
        }
        all.extend((from..=to).map(|n| format!("{a}{n}")));
    }
    (!all.is_empty()).then_some(all)
}

/// One use of a sheet, to ask what its texts say there.
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub schematic: &'a Schematic,
    /// A place in [`Schematic::instances`].
    pub instance: usize,
    /// Fills in the names of nets, once they are known.
    pub nets: Option<&'a Nets>,
}

/// Whose text it is, which decides what its variables mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Sheet,
    Symbol(usize),
    Label(usize),
    /// A child sheet.
    Child(usize),
}

impl<'a> Page<'a> {
    pub fn new(schematic: &'a Schematic, instance: usize) -> Option<Self> {
        let page = Self {
            schematic,
            instance,
            nets: None,
        };
        page.schematic
            .sheets
            .get(page.schematic.instances.get(instance)?.sheet)?;
        Some(page)
    }

    fn place(&self) -> &'a SheetInstance {
        &self.schematic.instances[self.instance]
    }

    pub fn sheet(&self) -> &'a Sheet {
        &self.schematic.sheets[self.place().sheet]
    }

    fn of(&self, symbol: &'a Symbol) -> Option<&'a SymbolInstance> {
        symbol.instances.iter().find(|i| i.path == self.place().path)
    }

    pub fn unit(&self, symbol: &'a Symbol) -> u32 {
        self.of(symbol).map_or(symbol.unit, |i| i.unit)
    }

    /// Without the letter of its unit.
    pub fn reference(&self, symbol: &'a Symbol) -> &'a str {
        let own = self.of(symbol).map(|i| &*i.reference).filter(|r| !r.is_empty());
        own.or_else(|| property(&symbol.properties, "Reference"))
            .filter(|r| !r.is_empty())
            .unwrap_or("U?")
    }

    /// With the letter of its unit, if it has several.
    pub fn full_reference(&self, symbol: &'a Symbol) -> String {
        let def = symbol.def.and_then(|d| self.sheet().library.get(d));
        let several = def.is_some_and(|d| d.units.iter().any(|u| u.unit > 1));
        let letters = if several {
            unit_letters(self.unit(symbol))
        } else {
            String::new()
        };
        format!("{}{letters}", self.reference(symbol))
    }

    /// The names of the sheets on the way here, `/power/input/`.
    pub fn path(&self) -> String {
        let mut names = vec![];
        let mut at = Some(self.place());
        while let Some(i) = at.filter(|i| i.parent.is_some()) {
            names.push(i.name.replace('/', "{slash}"));
            // Parents always come first, so this ends.
            at = i.parent.and_then(|p| self.schematic.instances.get(p));
        }
        names.iter().rev().fold("/".to_owned(), |all, n| all + n + "/")
    }

    /// The text as it is drawn: variables filled in, and escaped characters as themselves.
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
            if next == out {
                break;
            }
            out = next;
        }
        out.into()
    }

    // shortcut: simulation results, net classes, expressions in @{} and the project's own
    // variables stay as written, fill them in once the model carries them.
    fn variable(&self, owner: Owner, name: &str, depth: u32) -> Option<String> {
        if depth > 4 {
            return None;
        }
        if let Some((who, rest)) = name.split_once(':')
            && let Some(found) = self.elsewhere(who, rest, depth)
        {
            return Some(found);
        }
        let sheet = self.sheet();
        let found = match owner {
            Owner::Sheet => None,
            Owner::Symbol(i) => self.of_symbol(sheet.symbols.get(i)?, i, name),
            Owner::Label(i) => {
                let label = sheet.labels.get(i)?;
                match (name, label.kind) {
                    ("CONNECTION_TYPE", LabelKind::Global(s) | LabelKind::Hierarchical(s)) => Some(
                        match s {
                            PortShape::Input => "Input",
                            PortShape::Output => "Output",
                            PortShape::Bidirectional => "Bidirectional",
                            PortShape::TriState => "Tri-State",
                            PortShape::Passive => "Passive",
                        }
                        .into(),
                    ),
                    ("NET_NAME" | "SHORT_NET_NAME", _) => self.net_name(Item::Label(i as u32), name),
                    _ => {
                        let own = label.properties.iter().find(|p| *p.name == *name);
                        own.map(|p| p.value.to_string())
                    }
                }
            }
            Owner::Child(i) => {
                let child = sheet.children.get(i)?;
                let path = format!("{}/{}", self.place().path, child.uuid);
                let below = self.schematic.instances.iter().position(|i| *i.path == *path);
                let own = match name {
                    "SHEETNAME" => Some(&*child.name),
                    "SHEETFILE" => Some(&*child.file),
                    _ => property(&child.properties, name),
                };
                let below = below.map(|instance| Self { instance, ..*self });
                own.map(str::to_owned)
                    .or_else(|| below?.variable(Owner::Sheet, name, depth + 1))
            }
        };
        found
            .or_else(|| self.of_sheet_fields(name))
            .or_else(|| self.of_sheet(name))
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
            _ => t.comments.get(comment?.checked_sub(1)?)?.to_string(),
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
            _ => {
                let (what, number) = name.strip_suffix(')')?.split_once('(')?;
                let (pin, def) = pins(self.sheet(), s, self.unit(s))
                    .enumerate()
                    .find(|(_, p)| *p.number == *number)?;
                match what {
                    "PIN_NAME" => def.name.to_string(),
                    "NET_NAME" | "SHORT_NET_NAME" => {
                        let pin = Item::Pin(index as u32, pin as u32);
                        self.net_name(pin, what)?
                    }
                    _ => return None,
                }
            }
        })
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
}

/// The value of a property, if it is there.
pub fn property<'a>(all: &'a [SchProperty], name: &str) -> Option<&'a str> {
    all.iter().find(|p| *p.name == *name).map(|p| &*p.text.text)
}

/// 1 is A, 26 is Z and 27 is AA.
// shortcut: always letters and no separator, take them from the project once the model has them.
fn unit_letters(mut unit: u32) -> String {
    let mut out = vec![];
    while unit > 0 {
        out.push(b'A' + ((unit - 1) % 26) as u8);
        unit = (unit - 1) / 26;
    }
    out.iter().rev().map(|&b| b as char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_count_in_letters() {
        assert_eq!(
            [0, 1, 26, 27, 52, 703].map(unit_letters),
            ["", "A", "Z", "AA", "AZ", "AAA"]
        );
    }

    #[test]
    fn stacked_pads_are_told_apart() {
        assert_eq!(stacked("[1-3, 5,A7-A8]").unwrap(), ["1", "2", "3", "5", "A7", "A8"]);
        for not in ["1", "[]", "[A1-B2]", "[3-1]", "[1-x]", "[1-4000000000]"] {
            assert_eq!(stacked(not), None, "{not}");
        }
    }
}
