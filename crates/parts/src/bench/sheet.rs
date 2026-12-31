//! The symbol of a part on a sheet of its own.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::{Mirror, Nm, Placement, Point, Rect, Schematic, Sheet, SheetInstance, Symbol, SymbolDef};
use ecad_nets::{Item, Nets};

use super::{Joined, extent};

/// Between the units of a symbol, in nanometres.
const APART: Nm = 5_080_000;

/// The units of a symbol side by side on a sheet, in as many rows as columns, each in the middle.
pub(super) fn schematic(symbol: &SymbolDef) -> Schematic {
    let mut units: Vec<_> = symbol
        .units
        .iter()
        .map(|unit| unit.unit)
        .filter(|unit| *unit > 0)
        .collect();
    units.sort_unstable();
    units.dedup();
    if units.is_empty() {
        units.push(1);
    }
    let columns = (1..).find(|n| n * n >= units.len()).unwrap_or(1);
    let (mut from, mut right, mut low) = (Point::ZERO, 0, 0);
    let mut widths: Vec<Nm> = vec![];
    let symbols = units.into_iter().enumerate().map(|(n, unit)| {
        if n > 0 && n % columns == 0 {
            (from, right) = (Point::new(0, low), 0);
        }
        let area = unit_extent(symbol, unit);
        let at = Point::new(
            on_grid(right + APART - area.min.x),
            on_grid(from.y + APART - area.min.y),
        );
        right = at.x + area.max.x;
        low = low.max(at.y + area.max.y);
        if n % columns == 0 {
            widths.push(right);
        }
        widths[n / columns] = right;
        Symbol {
            uuid: format!("{unit}").into(),
            def: Some(0),
            id: symbol.id.clone(),
            place: Placement { at, angle: 0.0 },
            mirror: Mirror::None,
            unit,
            body: 1,
            in_bom: true,
            on_board: true,
            in_positions: true,
            in_simulation: true,
            do_not_fit: false,
            properties: vec![],
            instances: vec![],
            src: None,
        }
    });
    let mut symbols: Vec<Symbol> = symbols.collect();
    let widest = widths.iter().copied().max().unwrap_or(0);
    for (n, symbol) in symbols.iter_mut().enumerate() {
        symbol.place.at.x += on_grid((widest - widths[n / columns]) / 2);
    }
    let sheet = Sheet {
        symbols: Arc::new(symbols),
        library: Arc::new(vec![Arc::new(symbol.clone())]),
        ..Default::default()
    };
    Schematic {
        sheets: Arc::new(vec![Arc::new(sheet)]),
        instances: Arc::new(vec![SheetInstance {
            sheet: 0,
            parent: None,
            name: "".into(),
            path: "/".into(),
            page: "1".into(),
        }]),
        ..Default::default()
    }
}

/// The box around the pins and the body of a unit, in its own coordinates.
fn unit_extent(symbol: &SymbolDef, unit: u32) -> Rect {
    let drawn = symbol
        .units
        .iter()
        .filter(|u| (u.unit == unit || u.unit == 0) && u.body <= 1);
    let area = drawn.fold(Rect::EMPTY, |area, u| {
        let pins = Rect::around(u.pins.iter().map(|pin| pin.at));
        u.shapes
            .iter()
            .map(|shape| extent(&shape.kind))
            .fold(area.union(pins), Rect::union)
    });
    if area.is_empty() {
        Rect::around([Point::ZERO])
    } else {
        area
    }
}

/// The next place on the grid that symbols are drawn on, so that pins are on it too.
fn on_grid(at: Nm) -> Nm {
    const GRID: Nm = 2_540_000;
    -(-at).div_euclid(GRID) * GRID
}

pub(super) fn joined_pins(schematic: &Schematic, nets: &Nets) -> Vec<Joined> {
    let Some(sheet) = schematic.sheets.first() else {
        return vec![];
    };
    let mut at: HashMap<_, usize> = HashMap::new();
    let mut joined: Vec<Joined> = Vec::new();
    for (n, symbol) in (0..).zip(sheet.symbols.iter()) {
        for (m, pin) in (0..).zip(ecad_nets::pins(sheet, symbol, symbol.unit)) {
            let Some(net) = nets.net(0, Item::Pin(n, m)) else {
                continue;
            };
            let place = *at.entry(net).or_insert_with(|| {
                joined.push(Joined {
                    names: vec![],
                    numbers: vec![],
                    on_sheet: Some(net),
                    has_pad: false,
                });
                joined.len() - 1
            });
            let pins = &mut joined[place];
            for number in ecad_nets::stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]) {
                if !number.is_empty() && !pins.numbers.iter().any(|known| **known == *number) {
                    pins.numbers.push(number.into());
                }
            }
            if !matches!(&*pin.name, "" | "~") && !pins.names.contains(&pin.name) {
                pins.names.push(pin.name.clone());
            }
        }
    }
    joined
}
