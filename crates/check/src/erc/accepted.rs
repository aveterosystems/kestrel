//! What tells a finding from others in the project file, so that it can be accepted.
//!
//! Which paths a kind goes by is ported from KiCad's `eeschema/erc/erc.cpp` and `eeschema/connection_graph.cpp`, and
//! the words from `eeschema/sch_marker.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Exclusion, Schematic, Severity, Whose};
use ecad_nets::{Item, Page, bodies};

use super::{Finding, Kind, Spot};
use crate::accepted::{Mark, TOLD_BY, accepted};

/// Which uses of sheets a finding goes by. One without any is the same wherever its sheet is used.
#[derive(Clone, Copy, PartialEq)]
enum Paths {
    None,
    Sheet,
    First,
    Both,
}

fn paths(kind: Kind, first: Spot) -> Paths {
    use Kind::*;
    match kind {
        DuplicateSheetNames
        | DifferentUnitFootprint
        | UndefinedNetclass
        | LibSymbolIssues
        | LibSymbolMismatch
        | FootprintLinkIssues
        | FootprintFilter
        | EndpointOffGrid
        | SimulationModelIssue => Paths::None,
        PinNotConnected if matches!(first.1, Item::SheetPin(..)) => Paths::None,
        UnresolvedVariable
        | TextWarning
        | TextError
        | LabelMultipleWires
        | FourWayJunction
        | BusToBusConflict
        | BusToNetConflict
        | NetNotBusMember
        | WireDangling
        | UnconnectedWireEndpoint
        | LabelDangling
        | IsolatedPinLabel => Paths::Sheet,
        PinToPin | DifferentUnitNet | DuplicatePins | SameLocalGlobalLabel | SameLocalGlobalPower | SimilarLabels
        | SimilarPower | SimilarLabelAndPower | MultipleNetNames | FieldNameWhitespace => Paths::Both,
        PinNotConnected | PinNotDriven | PowerPinNotDriven | NoConnectConnected | NoConnectDangling
        | SingleGlobalLabel | DuplicateReference | UnitValueMismatch | HierLabelMismatch | GroundPinNotGround
        | DiodeAcrossSupply | StackedPinName | Unannotated | ExtraUnits | MissingUnit | MissingInputPin
        | MissingBidiPin | MissingPowerPin => Paths::First,
    }
}

impl Finding {
    /// What the project has once it is accepted.
    pub fn exclusion(&self, schematic: &Schematic) -> Exclusion {
        let path = |instance: u32| schematic.instances.get(instance as usize).map_or("", |used| &used.path);
        let here = path(self.instance);
        let mut items: Vec<Spot> = self.items.iter().take(TOLD_BY).copied().collect();
        let of = |n: usize| items.get(n).map_or("", |spot: &Spot| path(spot.0));
        let mut told = match items.first().map_or(Paths::None, |first| paths(self.kind, *first)) {
            Paths::None => "||".to_owned(),
            Paths::Sheet => format!("{here}||"),
            Paths::First => format!("{here}|{}|", of(0)),
            Paths::Both => format!("{here}|{}|{}", of(0), of(1)),
        };
        if let Some(first) = items.first_mut()
            && let Some((whole, text)) = text_in(self.kind, *first, schematic)
        {
            first.1 = whole;
            told = format!("{text}|{told}");
        }
        let whose = |spot: &Spot| whose(schematic, *spot).unwrap_or_default();
        Exclusion {
            kind: self.kind.key().into(),
            at: self.at,
            layer: None,
            items: items.iter().map(whose).collect(),
            told: told.into(),
            comment: "".into(),
            written: None,
        }
    }
}

/// The text a finding is about and what it is a part of, when KiCad goes by those, as the text has no lasting uuid.
fn text_in(kind: Kind, (instance, item): Spot, schematic: &Schematic) -> Option<(Item, &str)> {
    let sheet = schematic
        .sheets
        .get(schematic.instances.get(instance as usize)?.sheet)?;
    match (kind, item) {
        (Kind::TextWarning | Kind::TextError, Item::Field(i, n)) => {
            let field = sheet.symbols.get(i as usize)?.properties.get(n as usize)?;
            Some((Item::Symbol(i), &field.text.text))
        }
        (Kind::UnresolvedVariable, Item::SheetPin(i, n)) => Some((
            Item::Sheet(i),
            &sheet.children.get(i as usize)?.pins.get(n as usize)?.text,
        )),
        _ => None,
    }
}

/// Where something on a sheet is from. `None` for something that is not there.
fn whose(schematic: &Schematic, (instance, item): Spot) -> Option<Whose> {
    let used = schematic.instances.get(instance as usize)?;
    let sheet = schematic.sheets.get(used.sheet)?;
    let (part, src) = match item {
        Item::Symbol(i) | Item::Field(i, _) => (None, sheet.symbols.get(i as usize)?.src),
        Item::Wire(i) => (None, sheet.wires.get(i as usize)?.src),
        Item::Junction(i) => (None, sheet.junctions.get(i as usize)?.src),
        Item::NoConnect(i) => (None, *sheet.no_connect_sources.get(i as usize)?),
        Item::BusEntry(i) => (None, *sheet.bus_entry_sources.get(i as usize)?),
        Item::Label(i) => (None, sheet.labels.get(i as usize)?.src),
        Item::Sheet(i) => (None, sheet.children.get(i as usize)?.src),
        Item::SheetPin(i, n) => {
            let child = sheet.children.get(i as usize)?;
            // One that was made here has no number, so it goes by its place.
            let own = child.pins.get(n as usize)?.src;
            own.map_or((child.src, Some(n)), |own| (None, Some(own)))
        }
        Item::Text(i) => (None, sheet.texts.get(i as usize)?.src),
        Item::Picture(i) => (None, sheet.pictures.get(i as usize)?.src),
        Item::Table(i) | Item::Cell(i, _) => (None, sheet.tables.get(i as usize)?.src),
        Item::Shape(i) => (None, sheet.shapes.get(i as usize)?.src),
        Item::Pin(i, n) => {
            let symbol = sheet.symbols.get(i as usize)?;
            let unit = Page::new(schematic, instance as usize)?.unit(symbol);
            let pin = bodies(sheet, symbol, unit)
                .flat_map(|body| &body.pins)
                .nth(n as usize)?;
            let mut all = sheet.library.get(symbol.def?)?.units.iter().flat_map(|unit| &unit.pins);
            let place = all.position(|other| std::ptr::eq(other, pin))?;
            (symbol.src, Some(place as u32))
        }
    };
    Some(Whose {
        sheet: used.sheet as u32,
        part,
        src,
    })
}

/// Marks what the project accepts. Done last, so that accepting something changes nothing else.
pub(super) fn mark(schematic: &Schematic, found: &mut [Finding]) {
    let exclusions = &schematic.check_settings.exclusions;
    if exclusions.is_empty() {
        return;
    }
    let named: Vec<Exclusion> = found.iter().map(|finding| finding.exclusion(schematic)).collect();
    let marks: Vec<Mark> = named.iter().map(Mark::of).collect();
    for (finding, covered) in found.iter_mut().zip(accepted(exclusions, &marks)) {
        if covered.is_some() {
            (finding.severity, finding.accepted) = (Severity::Excluded, covered);
        }
    }
}
