//! Draws the symbols of KiCad's library again from nothing but their pins, and checks that nothing is lost or drawn
//! over something else.
//!
//! ```sh
//! cargo test --release -p ecad-make --test kicad_symbols -- --ignored --nocapture
//! ```

use std::collections::BTreeSet;

use ecad_kicad::{KicadFolders, load_symbols};
use ecad_make::symbol::{Change, Part, Pin, changed, make};
use ecad_model::{PinDef, PinKind, SymbolDef};

/// Every pin with its number and what it does, as a datasheet lists them.
fn listed(symbol: &SymbolDef) -> Vec<Pin> {
    let units = symbol.units.iter().filter(|unit| unit.body < 2);
    let pins = units.flat_map(|unit| unit.pins.iter().map(move |pin| (unit.unit, pin)));
    let several = symbol.units.iter().any(|unit| unit.unit > 1);
    let pin = |(unit, pin): (u32, &PinDef)| Pin {
        number: pin.number.to_string(),
        name: pin.name.to_string(),
        kind: Some(pin.kind),
        unit: if several && unit > 0 {
            unit.to_string()
        } else {
            String::new()
        },
        ..Pin::default()
    };
    pins.map(pin).collect()
}

fn numbers(symbol: &SymbolDef) -> BTreeSet<String> {
    let units = symbol.units.iter().filter(|unit| unit.body < 2);
    let pins = units.flat_map(|unit| &unit.pins);
    pins.flat_map(|pin| ecad_nets::stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]))
        .collect()
}

#[test]
#[ignore = "needs KiCad's libraries"]
fn symbols_of_kicad_can_be_drawn_from_their_pins() {
    let folder = KicadFolders::installed().unwrap().shared.join("symbols");
    let (mut drawn, mut refused, mut copied) = (0, vec![], 0);
    for file in std::fs::read_dir(folder).unwrap().flatten() {
        let Ok(library) = load_symbols(&file.path()) else {
            continue;
        };
        for (n, symbol) in library.symbols.iter().enumerate() {
            let pins = listed(symbol);
            if symbol.power || pins.len() < 3 {
                continue;
            }
            let part = Part {
                name: "Part".into(),
                pins,
                ..Part::default()
            };
            match make(&part) {
                Err(why) => refused.push(format!("{}: {why}", symbol.id)),
                Ok(made) => {
                    drawn += 1;
                    assert_eq!(numbers(&made.symbol), numbers(symbol), "{}", symbol.id);
                    let found = ecad_check::symbol::check(&made.symbol);
                    // Wrong kinds are those of the library.
                    let own: Vec<_> = found
                        .iter()
                        .filter(|f| !f.text.contains("looks like a supply"))
                        .collect();
                    assert!(own.is_empty(), "{}: {own:?}", symbol.id);
                    if let Some(folder) = std::env::var_os("MADE") {
                        let name = symbol.id.replace([':', '/', '"'], "_");
                        let text = made.text.replace("\"Part", &format!("\"{name}"));
                        std::fs::write(std::path::Path::new(&folder).join(format!("{name}.kicad_sym")), text).unwrap();
                    }
                }
            }
            copied += usize::from(copy_with_pad(&library.with_text(n).unwrap()));
        }
    }
    refused.iter().take(20).for_each(|line| println!("{line}"));
    println!(
        "drawn {drawn}, refused {}, copied with a pin more {copied}",
        refused.len()
    );
    assert!(drawn > 5_000 && refused.len() * 50 < drawn);
}

/// Adds the pin of a pad under the body, and checks that nothing else changed.
fn copy_with_pad(symbol: &SymbolDef) -> bool {
    let pad = Pin {
        number: "EP9".into(),
        name: "EP".into(),
        kind: Some(PinKind::Passive),
        ..Pin::default()
    };
    let change = Change {
        name: "Copy".into(),
        add: vec![pad],
        ..Change::default()
    };
    let Ok(made) = changed(symbol, &change) else {
        return false;
    };
    let all = |symbol: &SymbolDef| -> Vec<PinDef> { symbol.units.iter().flat_map(|unit| unit.pins.clone()).collect() };
    let (before, after) = (all(symbol), all(&made.symbol));
    assert_eq!(after.len(), before.len() + 1, "{}", symbol.id);
    assert!(before.iter().all(|pin| after.contains(pin)), "{}", symbol.id);
    true
}
