//! The schematic laid out for the checks, and the place where their findings go.

use std::collections::HashSet;

use ecad_model::*;
use ecad_nets::{Group, Item, Nets, Page, property};

use super::ends::Ends;
use super::{Finding, Kind, Spot};

/// A pin on one use of a sheet.
#[derive(Clone, Copy)]
pub(super) struct Pin<'a> {
    pub instance: u32,
    pub symbol: u32,
    /// Its place among the pins of the symbol.
    pub place: u32,
    pub owner: &'a Symbol,
    pub definition: &'a SymbolDef,
    pub pin: &'a PinDef,
    pub at: Point,
}

impl Pin<'_> {
    pub fn spot(&self) -> Spot {
        (self.instance, Item::Pin(self.symbol, self.place))
    }

    /// Whether it names a net on every sheet. Hidden power inputs of parts did so in old files.
    pub fn is_global_power(&self) -> bool {
        let owner = self.definition;
        self.pin.kind == PinKind::PowerIn && !owner.local && (owner.power || !self.pin.visible)
    }

    pub fn is_power(&self) -> bool {
        self.is_global_power() || (self.pin.kind == PinKind::PowerIn && self.definition.local)
    }

    /// Whether the two are one pin that was drawn several times.
    pub fn is_stacked(&self, other: &Self) -> bool {
        let loose = |p: &Self| matches!(p.pin.kind, PinKind::Passive | PinKind::Free);
        (self.symbol, self.at, &self.pin.name) == (other.symbol, other.at, &other.pin.name)
            && (self.pin.kind == other.pin.kind || loose(self) || loose(other))
    }
}

pub(super) struct Checker<'a> {
    pub schematic: &'a Schematic,
    pub nets: &'a Nets,
    pub settings: &'a ErcSettings,
    /// One for each use of a sheet.
    pub pages: Vec<Page<'a>>,
    /// By the use of a sheet, then by symbol.
    pub pins: Vec<Vec<Vec<Pin<'a>>>>,
    /// By the use of a sheet.
    pub ends: Vec<Ends>,
    found: Vec<Finding>,
}

impl<'a> Checker<'a> {
    /// `None` when the uses of the sheets do not fit the sheets, which no file gives.
    pub fn new(schematic: &'a Schematic, nets: &'a Nets, settings: &'a ErcSettings) -> Option<Self> {
        let page = |i| {
            let page = Page::new(schematic, i)?;
            let nets = Some(nets);
            Some(Page { nets, ..page })
        };
        let pages: Vec<Page> = (0..schematic.instances.len()).map(page).collect::<Option<_>>()?;
        let pins: Vec<_> = pages.iter().map(|p| pins_of(p)).collect();
        let ends = pages
            .iter()
            .zip(&pins)
            .map(|(p, pins)| Ends::new(p.sheet(), pins))
            .collect();
        Some(Self {
            schematic,
            nets,
            settings,
            pages,
            pins,
            ends,
            found: vec![],
        })
    }

    /// The first use of every sheet, for what is the same wherever a sheet is used.
    pub fn first_uses(&self) -> Vec<usize> {
        let mut seen = HashSet::new();
        let uses = 0..self.pages.len();
        uses.filter(|&i| seen.insert(self.schematic.instances[i].sheet))
            .collect()
    }

    pub fn sheet(&self, instance: u32) -> &'a Sheet {
        self.pages[instance as usize].sheet()
    }

    pub fn pin(&self, (instance, item): Spot) -> Option<&Pin<'a>> {
        let Item::Pin(symbol, place) = item else { return None };
        self.pins[instance as usize].get(symbol as usize)?.get(place as usize)
    }

    /// The pins of a group.
    pub fn pins_on(&self, group: &Group) -> Vec<Pin<'a>> {
        let pins = group.items.iter().filter_map(|&i| self.pin((group.instance, i)));
        pins.copied().collect()
    }

    /// Everything a net is made of.
    pub fn groups_like(&self, group: &Group) -> impl Iterator<Item = &'a Group> {
        let all = self.nets.groups();
        self.nets.groups_of(group.net).iter().map(|&g| &all[g as usize])
    }

    /// The groups to check one by one. What a sheet names itself is checked where the sheet is
    /// used first, as it would only be found again on every other use.
    pub fn groups(&self) -> Vec<&'a Group> {
        let mut seen = HashSet::new();
        let new = |g: &&Group| {
            let sheet = self.schematic.instances[g.instance as usize].sheet;
            g.driver.is_none_or(|d| seen.insert((sheet, d)))
        };
        self.nets.groups().iter().filter(new).collect()
    }

    pub fn at(&self, spot: Spot) -> Point {
        place(self.schematic, spot).unwrap_or_default()
    }

    pub fn severity(&self, kind: Kind) -> Severity {
        let own = self.settings.severities.get(kind.key()).filter(|_| kind.adjustable());
        own.copied().unwrap_or(kind.usual())
    }

    pub fn wants(&self, kind: Kind) -> bool {
        self.severity(kind) != Severity::Ignore
    }

    /// Adds a finding at the first of its items.
    pub fn report(&mut self, kind: Kind, items: Vec<Spot>, text: String) {
        let Some(&first) = items.first() else { return };
        let at = self.at(first);
        self.report_at(kind, items, at, text);
    }

    /// Adds a finding on the sheet of the first of its items.
    pub fn report_at(&mut self, kind: Kind, items: Vec<Spot>, at: Point, text: String) {
        self.report_as(self.severity(kind), kind, items, at, text);
    }

    pub fn report_as(&mut self, severity: Severity, kind: Kind, items: Vec<Spot>, at: Point, text: String) {
        let Some(&(instance, _)) = items.first() else { return };
        if severity == Severity::Ignore {
            return;
        }
        self.found.push(Finding {
            kind,
            severity,
            instance,
            items,
            at,
            text,
        });
    }

    /// The findings, with those the project accepts marked.
    pub fn finish(self) -> Vec<Finding> {
        let mut found = self.found;
        for f in &mut found {
            let path = &self.schematic.instances[f.instance as usize].path;
            // shortcut: goes by kind and place but not by the uuids of the items, which the model
            // has only for symbols and sheets. Look at them once two findings of one kind can meet
            // at a point.
            let accepted = self
                .settings
                .exclusions
                .iter()
                .any(|e| *e.kind == *f.kind.key() && e.at == f.at && (e.sheet.is_empty() || e.sheet == *path));
            if accepted {
                f.severity = Severity::Excluded;
            }
        }
        found.sort_by_key(|f| (f.instance, f.kind));
        found.dedup();
        found
    }
}

fn pins_of<'a>(page: &Page<'a>) -> Vec<Vec<Pin<'a>>> {
    let sheet = page.sheet();
    let of = |(n, owner): (usize, &'a Symbol)| {
        let definition = owner.def.and_then(|d| sheet.library.get(d));
        let pins = ecad_nets::pins(sheet, owner, page.unit(owner)).enumerate();
        let pins = pins.filter_map(|(place, pin)| {
            Some(Pin {
                instance: page.instance as u32,
                symbol: n as u32,
                place: place as u32,
                owner,
                definition: definition?,
                pin,
                at: owner.apply(pin.at),
            })
        });
        pins.collect()
    };
    sheet.symbols.iter().enumerate().map(of).collect()
}

/// Where something is on its sheet. Shapes have no one place.
pub fn place(schematic: &Schematic, (instance, item): Spot) -> Option<Point> {
    let page = Page::new(schematic, instance as usize)?;
    let sheet = page.sheet();
    Some(match item {
        Item::Symbol(i) => sheet.symbols.get(i as usize)?.place.at,
        Item::Field(i, n) => sheet.symbols.get(i as usize)?.properties.get(n as usize)?.text.at,
        Item::Wire(i) => sheet.wires.get(i as usize)?.start,
        Item::Junction(i) => sheet.junctions.get(i as usize)?.at,
        Item::NoConnect(i) => *sheet.no_connects.get(i as usize)?,
        Item::BusEntry(i) => sheet.bus_entries.get(i as usize)?.0,
        Item::Label(i) => sheet.labels.get(i as usize)?.at,
        Item::Sheet(i) => sheet.children.get(i as usize)?.at,
        Item::SheetPin(i, n) => sheet.children.get(i as usize)?.pins.get(n as usize)?.at,
        Item::Text(i) => sheet.texts.get(i as usize)?.at,
        Item::Pin(i, n) => {
            let symbol = sheet.symbols.get(i as usize)?;
            let pin = ecad_nets::pins(sheet, symbol, page.unit(symbol)).nth(n as usize)?;
            symbol.apply(pin.at)
        }
        Item::Shape(_) => return None,
    })
}

/// The value of a symbol's property on one use of its sheet, with variables filled in.
pub(super) fn shown_property(page: &Page, symbol: usize, name: &str) -> String {
    let symbols = &page.sheet().symbols;
    let text = symbols.get(symbol).and_then(|s| property(&s.properties, name));
    text.map_or(String::new(), |t| {
        page.shown(ecad_nets::Owner::Symbol(symbol), t).into_owned()
    })
}
