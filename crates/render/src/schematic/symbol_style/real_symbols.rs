//! The symbols of KiCad's own library, and those of its demos and tests.

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use ecad_model::*;
use ecad_nets::{Item, Nets, Page};

use super::{
    SymbolStyle::{self, *},
    kinds::KINDS,
    matching::find,
    tests::{dots, pin_ends, style},
    texts::Drawn,
};
use crate::schematic::{Lettering, SheetScene, SheetStyle};
use common::{corpus, files, installed};

#[path = "../../../../kicad/tests/common/mod.rs"]
mod common;

/// The furthest that anything in one drawing is from the other, in millimetres.
fn apart(a: &SymbolDef, b: &SymbolDef) -> f64 {
    let (a, b) = (dots(a), dots(b));
    let nearest = |p: &Point, all: &[Point]| all.iter().map(|q| p.distance(*q)).fold(f64::MAX, f64::min);
    let furthest = |a: &[Point], b: &[Point]| a.iter().map(|p| nearest(p, b)).fold(0.0, f64::max);
    furthest(&a, &b).max(furthest(&b, &a)) / 1e6
}

/// `cargo test --release -p ecad-render symbol_style -- --ignored --nocapture` prints how close they are.
#[test]
#[ignore = "needs KiCad"]
fn every_pair_of_kicads_becomes_the_other_with_its_pins_in_place() {
    let library = ecad_kicad::load_symbols(&installed().join("symbols/Device.kicad_sym"))
        .unwrap()
        .symbols;
    let named = |name: &str| library.iter().find(|s| *s.id == format!("Device:{name}"));
    let names = library.iter().filter_map(|s| s.id.strip_prefix("Device:"));
    let pairs: Vec<_> = names
        .filter(|name| name.contains("_US"))
        .map(|name| (name.replace("_US", ""), name))
        .collect();
    assert_eq!(pairs.len(), 30);
    let (mut known, mut met) = (0, BTreeSet::new());
    for (european, american) in &pairs {
        let (one, other) = (named(european).expect("a pair"), named(american).unwrap());
        let mut pins = [pin_ends(one), pin_ends(other)];
        pins.iter_mut().for_each(|p| p.sort());
        if pins[0] != pins[1] {
            assert_eq!(american, &"Thermistor_US");
            assert_eq!((style(one), style(other)), (None, None));
            println!("{european}: pins don't match, kept as is");
            continue;
        }
        known += 1;
        let (there, back) = (American.redraw(one).unwrap(), European.redraw(other).unwrap());
        let kinds = [one, other].map(|symbol| match find(symbol).unwrap().kind {
            Cow::Borrowed(kind) => KINDS.iter().position(|k| std::ptr::eq(k, kind)).unwrap(),
            Cow::Owned(_) => panic!("{european} is not in the table"),
        });
        assert_eq!(kinds[0], kinds[1]);
        met.insert(kinds[0]);
        assert_eq!((pin_ends(&there), pin_ends(&back)), (pin_ends(one), pin_ends(other)));
        let again = European.redraw(&there).unwrap();
        let off = [apart(&there, other), apart(&back, one), apart(&again, one)];
        println!("{european}: {off:.3?} mm");
        // The link of the breakers has its gaps elsewhere, and the arrow through the resistor keeps its head.
        let near = if american.starts_with("Circuit") || *european == "R_Variable" {
            0.3
        } else {
            0.08
        };
        assert!(off.iter().all(|o| *o <= near), "{european} is {off:?} mm off");
    }
    // The two thermistors with an arrow are one kind here.
    assert_eq!((known, met.len(), KINDS.len()), (29, 28, 28));
}

/// What it is drawn as, for people to read.
fn kind_of(def: &SymbolDef, style: SymbolStyle) -> String {
    let kind = find(def).unwrap().kind;
    let pins = kind.pins.len();
    let size = if matches!(kind, Cow::Owned(_)) {
        "own size"
    } else {
        "size of KiCad's"
    };
    let marks = [kind.marks.lines, kind.marks.arcs, kind.marks.circles, kind.marks.texts];
    let strokes = kind.bodies.each_ref().map(Vec::len);
    format!(
        "{} {style:?}, {pins} pins, {size}, marks {marks:?}, strokes {strokes:?}",
        &kind.letters[..1]
    )
}

/// Words in the name of a symbol that is neither a resistor nor a capacitor.
const OTHER_THINGS: [&str; 16] = [
    "led",
    "diode",
    "fuse",
    "coil",
    "induct",
    "ferrite",
    "bead",
    "conn",
    "crystal",
    "xtal",
    "jumper_",
    "relay",
    "switch",
    "lamp",
    "batter",
    "testpoint",
];

/// Prints what is recognised in KiCad's own demos and tests, under which names, and what comes close but is left alone.
#[test]
#[ignore = "needs the corpus"]
fn real_schematics_hold_nothing_that_is_taken_for_something_else() {
    let tops = files(&[corpus().join("demos"), corpus().join("qa/data")], |n| {
        n.ends_with(".kicad_sch")
    });
    let (mut found, mut left) = (BTreeMap::new(), BTreeMap::new());
    let mut read = 0;
    for top in &tops {
        let Ok(loaded) = ecad_kicad::load_schematic(top) else {
            continue;
        };
        read += 1;
        let sheet = &loaded.schematic.sheets[0];
        for (i, def) in sheet.library.iter().enumerate() {
            let uses = sheet.symbols.iter().filter(|s| s.def == Some(i)).count();
            let reference = ecad_nets::property(&def.properties, "Reference")
                .unwrap_or("")
                .to_owned();
            let into = match style(def) {
                Some(style) => {
                    let there = [European, American].map(|style| style.redraw(def));
                    assert!(
                        there.iter().flatten().all(|new| pin_ends(new) == pin_ends(def)),
                        "{}",
                        def.id
                    );
                    let name = def.id.to_lowercase();
                    let odd = OTHER_THINGS.iter().find(|word| name.contains(**word));
                    assert_eq!(odd, None, "{name}, {}", kind_of(def, style));
                    found.entry(kind_of(def, style)).or_insert_with(BTreeMap::new)
                }
                None if reference.starts_with(['R', 'C', 'T', 'V', 'P']) => left.entry(reference.clone()).or_default(),
                None => continue,
            };
            let count: &mut [usize; 2] = into.entry((def.id.to_string(), reference)).or_default();
            *count = [count[0] + 1, count[1] + uses];
        }
    }
    println!("{read} of {} sheets read", tops.len());
    let mut total = [0; 2];
    for (kind, names) in &found {
        let all = names.values().fold([0; 2], |a, n| [a[0] + n[0], a[1] + n[1]]);
        total = [total[0] + all[0], total[1] + all[1]];
        println!("{kind}: {} definitions, {} symbols", all[0], all[1]);
        names.iter().for_each(|(name, n)| println!("    {name:?} {n:?}"));
    }
    println!("in all {} definitions, {} symbols\nleft as drawn:", total[0], total[1]);
    for (reference, names) in &left {
        names
            .iter()
            .for_each(|(name, n)| println!("    {reference} {} {n:?}", name.0));
    }
}

/// Prints how many texts of symbols with a new body would lie on it, and how many do once they have made room.
#[test]
#[ignore = "needs the corpus"]
fn no_text_of_real_schematics_lies_on_a_new_body() {
    let tops = files(&[corpus().join("demos"), corpus().join("qa/data")], |n| {
        n.ends_with(".kicad_sch")
    });
    let mut counts: BTreeMap<String, [usize; 6]> = BTreeMap::new();
    for top in &tops {
        let Ok(loaded) = ecad_kicad::load_schematic(top) else {
            continue;
        };
        let nets = Arc::new(Nets::build(&loaded.schematic));
        for (style, lettering) in [European, American]
            .into_iter()
            .flat_map(|style| [(style, Lettering::Plex), (style, Lettering::KiCad)])
        {
            let sheet_style = SheetStyle {
                lettering,
                symbols: style,
                variant: None,
                net_colours: None,
            };
            let scene = SheetScene::styled(&loaded.schematic, 0, &nets, sheet_style.clone()).unwrap();
            let plain = SheetStyle {
                lettering,
                symbols: AsDrawn,
                variant: None,
                net_colours: None,
            };
            let own = SheetScene::styled(&loaded.schematic, 0, &nets, plain).unwrap();
            let sheet = own.sheet();
            // As it would be if no text made room.
            let mut crowded = sheet_style.apply(&loaded.schematic, 0, Some(&nets));
            let drawn = Arc::make_mut(&mut Arc::make_mut(&mut crowded.sheets)[0]);
            drawn.symbols = sheet.symbols.clone();
            let crowded = Page {
                nets: Some(&nets),
                ..Page::new(&crowded, 0).unwrap()
            };
            let count = counts.entry(format!("{style:?}, {lettering:?}")).or_default();
            for (i, symbol) in sheet.symbols.iter().enumerate() {
                let Some(found) = symbol.def.and_then(|def| style.other(&sheet.library[def])) else {
                    continue;
                };
                let covered = |page: &Page| {
                    let drawn = Drawn::new(page, i, &found, &sheet_style);
                    drawn.covered.iter().map(|text| text.0).collect::<Vec<_>>()
                };
                let (before, after) = (covered(&crowded), covered(&scene.page()));
                assert_eq!(after, [0; 0], "{}: {}", top.display(), own.page().reference(symbol));
                count[0] += 1;
                count[1] += before.len();
                count[2] += after.len();
                for field in 0..symbol.properties.len() {
                    let item = Item::Field(i as u32, field as u32);
                    let by = scene.text_shift(item);
                    assert_eq!(by != Point::ZERO, before.contains(&field), "{}", top.display());
                    let (was, is) = (own.item_bounds(item), scene.item_bounds(item));
                    if by == Point::ZERO {
                        assert_eq!(was, is);
                        continue;
                    }
                    assert_eq!((was.min + by, was.max + by), (is.min, is.max));
                    // What else is there, of the symbol itself and of the sheet.
                    let near = |scene: &SheetScene, area: Rect| {
                        let own = |item: &Item| matches!(item, Item::Field(n, _) | Item::Symbol(n) | Item::Pin(n, _) if *n == i as u32);
                        let there = scene.pick_box(area, true).into_iter().filter(|other| *other != item);
                        there.partition::<Vec<_>, _>(own)
                    };
                    let (mine, others) = near(&scene, is);
                    count[3] += usize::from(mine.iter().any(|item| matches!(item, Item::Field(..) | Item::Pin(..))));
                    count[4] += usize::from(!near(&own, was).1.is_empty());
                    count[5] += usize::from(!others.is_empty());
                    let is_text = |other: &&Item| match other {
                        // One can be a frame that the symbol stands in.
                        Item::Text(_) => !near(&own, was).1.contains(other),
                        other => matches!(
                            other,
                            Item::Field(..) | Item::Label(_) | Item::Sheet(_) | Item::SheetPin(..)
                        ),
                    };
                    let name = format!("{} {}", top.display(), own.page().reference(symbol));
                    assert_eq!(others.iter().find(is_text), None, "{name}: a text on another");
                    if !others.is_empty() {
                        println!("{style:?} {name}, field {field}: {others:?}");
                    }
                }
            }
        }
    }
    for (style, [symbols, before, after, mine, had, has]) in counts {
        println!("{style}: {symbols} symbols with a new body; texts on it: {before} before, {after} after");
        println!("    of those moved, {mine} touch a text or pin of their own, {has} touch another thing ({had} did)");
    }
}
