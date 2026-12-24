//! Whether the copy of a symbol in a schematic is still as its library has it.
//!
//! Ported from KiCad: LIB_SYMBOL::Compare of eeschema/lib_symbol.cpp, EDA_SHAPE::Compare of
//! common/eda_shape.cpp and CheckDuplicatePins of eeschema/symbol_checker.cpp.
//! Copyright (C) 2004-2015 Jean-Pierre Charras, jp.charras at wanadoo.fr
//! Copyright (C) 2008 Wayne Stambaugh <stambaughw@gmail.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::*;
use ecad_nets::{property, stacked};

/// What is different, for the end of a sentence.
pub(super) fn difference(library: &SymbolDef, copy: &SymbolDef) -> Option<String> {
    let units = |s: &SymbolDef| s.units.iter().map(|u| u.unit).max().unwrap_or(0).max(1);
    let words = |s: &SymbolDef, name| -> Vec<String> {
        let text = property(&s.properties, name).unwrap_or("");
        text.split_whitespace().map(str::to_owned).collect()
    };
    if (library.power, library.local) != (copy.power, copy.local) {
        return Some("whether it is a power symbol".into());
    }
    if units(library) != units(copy) {
        return Some("the number of units".into());
    }
    if !same_drawing(library, copy) {
        return Some("the drawing".into());
    }
    let pin = other_pin(library, copy).or_else(|| other_pin(copy, library));
    if let Some(number) = pin {
        return Some(format!("pin {number}"));
    }
    if let Some(name) = other_field(library, copy) {
        return Some(format!("the field {name}"));
    }
    let same = |name| words(library, name) == words(copy, name);
    if !same(FILTERS) {
        return Some("the footprint filters".into());
    }
    if !same(KEYWORDS) {
        return Some("the keywords".into());
    }
    (library.pin_name_offset != copy.pin_name_offset).then(|| "the place of the pin names".into())
}

pub(super) const FILTERS: &str = "ki_fp_filters";
const KEYWORDS: &str = "ki_keywords";

/// Whether two pins share a number, which leaves open which of them to compare.
pub(super) fn repeats_a_number(symbol: &SymbolDef) -> bool {
    let mut all: Vec<(String, u32, (usize, usize))> = vec![];
    for (u, unit) in symbol.units.iter().enumerate() {
        for (p, pin) in unit.pins.iter().enumerate() {
            let numbers = stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]);
            all.extend(numbers.into_iter().map(|n| (n, unit.body, (u, p))));
        }
    }
    all.sort();
    // Body style 0 is part of every other.
    let clash = |a: &(String, u32, _), b: &(String, u32, _)| a.0 == b.0 && a.2 != b.2 && (a.1 == b.1 || a.1 == 0);
    all.windows(2).any(|w| clash(&w[0], &w[1]))
}

/// The number of a pin that `b` does not have in the same place.
fn other_pin<'a>(a: &'a SymbolDef, b: &SymbolDef) -> Option<&'a str> {
    a.units.iter().find_map(|unit| {
        let same = b.units.iter().filter(|u| (u.unit, u.body) == (unit.unit, unit.body));
        let there: Vec<&PinDef> = same.flat_map(|u| &u.pins).collect();
        let missing = |p: &&PinDef| !there.iter().any(|o| o.number == p.number && o.at == p.at);
        unit.pins.iter().find(missing).map(|p| &*p.number)
    })
}

/// The first field of the library that says something else in the copy. Those only the copy has are
/// fine.
fn other_field<'a>(library: &'a SymbolDef, copy: &SymbolDef) -> Option<&'a str> {
    const ALWAYS: [&str; 5] = ["Reference", "Value", "Footprint", "Datasheet", "Description"];
    // Older files keep the description under a name of its own.
    let old_name = |name: &str| if name == "Description" { "ki_description" } else { "" };
    let of_copy = |name: &str| property(&copy.properties, name).or(property(&copy.properties, old_name(name)));
    let differs = |p: &&SchProperty| match of_copy(&p.name) {
        Some(text) => *text != *p.text.text,
        None => !ALWAYS.contains(&&*p.name) || !p.text.text.is_empty(),
    };
    let fields = library.properties.iter().filter(|p| !p.name.starts_with("ki_"));
    fields.clone().find(differs).map(|p| &*p.name)
}

/// What there is to compare of a shape: its unit, body style and kind, then its lengths.
type Outline = (u32, u32, u8, Vec<Nm>, LineStyle, u8);

fn same_drawing(a: &SymbolDef, b: &SymbolDef) -> bool {
    let [a, b] = [a, b].map(outlines);
    // KiCad allows for rounding in what it works out itself.
    let near = |a: &[Nm], b: &[Nm]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 200);
    let same =
        |(a, b): (&Outline, &Outline)| (a.0, a.1, a.2, a.4, a.5) == (b.0, b.1, b.2, b.4, b.5) && near(&a.3, &b.3);
    a.len() == b.len() && a.iter().zip(&b).all(same)
}

fn outlines(symbol: &SymbolDef) -> Vec<Outline> {
    let shapes = symbol.units.iter().flat_map(|u| u.shapes.iter().map(move |s| (u, s)));
    let mut all: Vec<Outline> = shapes
        .map(|(u, s)| {
            let (kind, mut lengths) = lengths(&s.kind);
            lengths.push(s.width);
            (u.unit, u.body, kind, lengths, s.style, fill(&s.fill))
        })
        .collect();
    all.sort_by(|a, b| (a.0, a.1, a.2, &a.3, a.5).cmp(&(b.0, b.1, b.2, &b.3, b.5)));
    all
}

fn lengths(kind: &ShapeKind) -> (u8, Vec<Nm>) {
    let flat = |points: &[Point]| points.iter().flat_map(|p| [p.x, p.y]).collect();
    match kind {
        ShapeKind::Line { start, end } => (0, flat(&[*start, *end])),
        // Drawn from either end, it is the same arc.
        ShapeKind::Arc(a) => (1, flat(&[a.start.min(a.end), a.mid, a.start.max(a.end)])),
        ShapeKind::Circle { centre, radius } => (2, vec![centre.x, centre.y, *radius]),
        ShapeKind::Rect { a, b, radius } => (3, vec![a.x, a.y, b.x, b.y, *radius]),
        ShapeKind::Polygon(outlines) => (4, flat(&outlines.concat())),
        ShapeKind::Bezier(points) => (5, flat(points)),
    }
}

/// The kind of fill. KiCad does not compare the colours.
fn fill(fill: &SchFill) -> u8 {
    match fill {
        SchFill::None => 0,
        SchFill::Outline => 1,
        SchFill::Background => 2,
        SchFill::Colour(_) => 3,
        SchFill::Pattern(_) => 4,
    }
}
