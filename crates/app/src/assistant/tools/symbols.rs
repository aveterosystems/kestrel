//! `read_symbols`: the pins, footprints and datasheet of parts in the libraries.

use std::collections::BTreeMap;

use ecad_assist::{StepWords, Tool};
use ecad_check::erc::kind_name;
use ecad_model::SymbolDef;
use ecad_nets::diode_ends;
use ecad_parts::{Search, SymbolEntry, footprints_for, read_symbol};
use serde_json::{Value, json};

use super::{
    Answer, Known, given,
    steps::named,
    writing::{counted, listed},
};

/// How many footprints are named.
const FOOTPRINTS: usize = 8;

pub(super) fn tool() -> Tool {
    Tool {
        name: "read_symbols",
        about: "Pins of library parts by the ids that find_parts gives: number, name and type, with the footprints \
                that fit and the datasheet. Read it before you connect a part.",
        takes: json!({
            "symbols": { "type": "array", "items": { "type": "string" }, "description": "Ids, such as “Device:R”." },
            "functions": {
                "type": "string",
                "description": "Part of a pin function, such as “I2C1”. Gives which pins can have it.",
            },
        }),
        needs: &["symbols"],
        changes: false,
        words: StepWords {
            running: "Reading the pins of",
            done: "Read the pins of",
            failed: "Couldn't read the pins of",
            what: |given| named(given, "symbols", "parts"),
        },
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let ids = given::names(given, "symbols");
    if ids.is_empty() {
        return Err("Give the ids of the symbols, as find_parts has them.".to_owned());
    }
    let functions = given["functions"].as_str().map(str::to_lowercase);
    let search = known.libraries.search();
    let one = |id: &String| {
        let (library, entry) = search
            .index
            .find_symbol(id)
            .and_then(|place| search.index.symbol(place))
            .ok_or_else(|| no_symbol(search, id))?;
        let symbol = read_symbol(library, entry).map_err(|why| format!("Couldn't read {id}. {why}"))?;
        let mut out = vec![format!("{id}: {}", entry.description)];
        if !entry.datasheet.is_empty() && *entry.datasheet != *"~" {
            out.push(format!("Datasheet: {}", entry.datasheet));
        }
        out.push(footprints(known, search, entry));
        out.push(pins(&symbol));
        out.extend(functions.as_ref().map(|wanted| with_functions(&symbol, wanted)));
        Ok(out.join("\n"))
    };
    let all: Result<Vec<String>, String> = ids.iter().map(one).collect();
    Ok(Answer::new(all?.join("\n\n")))
}

fn no_symbol(search: &Search, id: &str) -> String {
    let name = id.rsplit(':').next().unwrap_or(id);
    let near = search.find(name, None, None).places;
    let near = near.iter().take(5).filter_map(|place| search.index.symbol(*place));
    let near: Vec<String> = near.map(|(library, symbol)| library.id(symbol)).collect();
    match near[..] {
        [] => format!("There's no symbol {id}. Look for it with find_parts."),
        _ => format!("There's no symbol {id}. Close: {}.", near.join(", ")),
    }
}

fn footprints(known: &Known, search: &Search, symbol: &SymbolEntry) -> String {
    if symbol.is_power {
        return "It names a supply and has no footprint.".to_owned();
    }
    let board = &known.design.board;
    let used: Vec<&str> = board.footprints.iter().map(|part| &*part.library).collect();
    let fit = footprints_for(&search.index, symbol, &used);
    format!("Footprints that fit: {}", listed(fit, FOOTPRINTS))
}

/// One line for each pin, by unit if there are several.
fn pins(symbol: &SymbolDef) -> String {
    let mut units: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    // The other body of a symbol has the same pins.
    for unit in symbol.units.iter().filter(|unit| unit.body < 2) {
        let line = |pin: &ecad_model::PinDef| {
            let hidden = if pin.visible { "" } else { ", hidden" };
            format!("- {} {}, {}{hidden}", pin.number, pin.name, kind_name(pin.kind))
        };
        units.entry(unit.unit).or_default().extend(unit.pins.iter().map(line));
    }
    units.retain(|_, pins| !pins.is_empty());
    let count = units.values().map(Vec::len).sum();
    let several = units.keys().any(|unit| *unit > 1);
    let mut out = vec![format!("{}:", counted(count, "pin"))];
    for (unit, pins) in units {
        if several {
            out.push(match unit {
                0 => "In every unit:".to_owned(),
                unit => format!("Unit {unit}:"),
            });
        }
        out.extend(pins);
    }
    // KiCad's TVS diodes name their pins A1 and A2 also where they only work one way round.
    if let Some((anode, cathode)) = diode_ends(symbol).filter(|(_, cathode)| *cathode.name != *"K") {
        out.push(format!(
            "Pin {} is the cathode and pin {} the anode.",
            cathode.number, anode.number
        ));
    }
    out.join("\n")
}

fn with_functions(symbol: &SymbolDef, wanted: &str) -> String {
    let fits = symbol
        .functions
        .iter()
        .filter(|f| f.name.to_lowercase().contains(wanted));
    let fits: Vec<String> = fits.map(|f| format!("{} on {}", f.name, f.pin)).collect();
    format!("Other functions with “{wanted}”: {}", listed(fits, 80))
}

#[cfg(test)]
mod tests {
    use ecad_kicad::parse_symbols;

    use super::*;

    #[test]
    fn a_tvs_diode_says_which_pin_is_the_cathode() {
        let text = r#"(kicad_symbol_lib (version 20241209) (generator "t") (symbol "SMF5V0A" (property "Reference" "D")
            (symbol "SMF5V0A_0_1" (polyline (pts (xy 1.27 1.27) (xy 1.27 -1.27) (xy -1.27 0) (xy 1.27 1.27))))
            (symbol "SMF5V0A_1_1"
                (pin passive line (at -3.81 0 0) (length 2.54) (name "A1") (number "1"))
                (pin passive line (at 3.81 0 180) (length 2.54) (name "A2") (number "2")))))"#;
        let read = |text: &str| pins(&parse_symbols(text.into(), "t".as_ref()).unwrap().symbols[0]);
        assert!(read(text).ends_with("- 2 A2, passive\nPin 1 is the cathode and pin 2 the anode."));
        let named = text.replace("\"A1\"", "\"K\"").replace("\"A2\"", "\"A\"");
        assert!(read(&named).ends_with("- 2 A, passive"));
    }
}
