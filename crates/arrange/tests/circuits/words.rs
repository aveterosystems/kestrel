//! Circuits written down as people would say them.
//!
//! ```text
//! power GND +3V3
//! [Supply]
//! U1 Regulator_Linear:AMS1117-3.3 AMS1117-3.3
//! VIN = U1.3 C1.1
//! _ = U1.1 R1.2
//! x = U1.7
//! ```
//! A group is in brackets, a net has its name or `_` before its pins, `x` lists pins that stay open, and `cut` those that
//! come off their nets first.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use ecad_arrange::{Join, NewPart, Pin, Request};
use ecad_kicad::{LoadedSymbols, load_symbols};
use ecad_model::SymbolDef;

use crate::common::installed;

/// A symbol of KiCad's libraries, which are read once.
pub fn symbol(id: &str) -> Arc<SymbolDef> {
    static KNOWN: LazyLock<Mutex<HashMap<String, Arc<LoadedSymbols>>>> = LazyLock::new(Mutex::default);
    let (library, name) = id.split_once(':').unwrap();
    let mut known = KNOWN.lock().unwrap();
    let loaded = known.entry(library.to_owned()).or_insert_with(|| {
        let file = format!("{library}.kicad_sym");
        // Parts that a trial made itself.
        let own = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/circuits/trials")
            .join(&file);
        let installed = || installed().join("symbols").join(&file);
        Arc::new(load_symbols(&if own.exists() { own } else { installed() }).unwrap())
    });
    let is_it = |s: &SymbolDef| s.id.rsplit(':').next() == Some(name);
    let at = loaded
        .symbols
        .iter()
        .position(is_it)
        .unwrap_or_else(|| panic!("no {id}"));
    let def = loaded.with_text(at).unwrap();
    Arc::new(SymbolDef { id: id.into(), ..def })
}

/// The request for a circuit written down like this.
pub fn request(text: &str) -> Request {
    let mut request = Request::default();
    let mut group: Option<Arc<str>> = None;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(names) = line.strip_prefix("power ") {
            let names = names.split_whitespace().map(|name| symbol(&format!("power:{name}")));
            request.power.extend(names);
        } else if let Some(name) = line.strip_prefix('[') {
            group = Some(name.trim_end_matches(']').into()).filter(|name: &Arc<str>| !name.is_empty());
        } else if let Some((name, pins)) = line.split_once(" = ") {
            let pins: Vec<&str> = pins.split_whitespace().collect();
            match name {
                "x" => request.unused.extend(pins.iter().map(|pin| Pin::read(pin))),
                "cut" => request.cut.extend(pins.iter().map(|pin| Pin::read(pin))),
                "_" => request.nets.push(Join::of(None, &pins)),
                name => request.nets.push(Join::of(Some(name), &pins)),
            }
        } else {
            let mut words = line.splitn(3, ' ');
            let (reference, id) = (words.next().unwrap(), words.next().unwrap());
            request.parts.push(NewPart {
                value: words.next().map(Into::into),
                group: group.clone(),
                ..NewPart::new(symbol(id), reference)
            });
        }
    }
    request
}
