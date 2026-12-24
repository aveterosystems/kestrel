//! Sheets as KiCad writes them, from the few words a test needs.

use std::hash::{DefaultHasher, Hash, Hasher};

use ecad_kicad::load_schematic;
use ecad_model::Schematic;
use ecad_nets::Nets;

use crate::common::Folder;

const LIBRARY: &str = r##"(lib_symbols
  (symbol "R" (property "Reference" "R") (symbol "R_1_1"
    (pin passive line (at -2.54 0 0) (length 1.27) (name "~") (number "1"))
    (pin passive line (at 2.54 0 180) (length 1.27) (name "~") (number "2"))))
  (symbol "GND" (power) (property "Reference" "#PWR") (symbol "GND_1_1"
    (pin power_in line (at 0 0 90) (length 0) (name "GND") (number "1"))))
  (symbol "HERE" (power local) (property "Reference" "#PWR") (symbol "HERE_1_1"
    (pin power_in line (at 0 0 90) (length 0) (name "HERE") (number "1"))))
  (symbol "MCU" (property "Reference" "U") (symbol "MCU_1_1"
    (pin input line (at 0 0 90) (length 0) (name "PA1") (number "1")
      (alternate "TX" output line) (alternate "NC" no_connect line))))
  (symbol "JP" (jumper_pin_groups ("1" "3")) (duplicate_pin_numbers_are_jumpers yes)
    (property "Reference" "JP") (symbol "JP_1_1"
    (pin passive line (at 0 0 0) (length 0) (name "") (number "1"))
    (pin passive line (at 0 -10 0) (length 0) (name "") (number "2"))
    (pin passive line (at 0 -20 0) (length 0) (name "") (number "2"))
    (pin passive line (at 0 -30 0) (length 0) (name "") (number "[3,4]")))))"##;

/// A uuid that is the same for the same words.
fn id(words: &str) -> String {
    let mut hasher = DefaultHasher::new();
    words.hash(&mut hasher);
    format!("00000000-0000-4000-8000-{:012x}", hasher.finish() >> 16)
}

/// The top sheet has the name `top`, and a child sheet the name it is given.
fn sheet(name: &str, body: &str) -> String {
    let name = id(name);
    format!("(kicad_sch (version 20250114) (generator \"eeschema\") (uuid \"{name}\") (paper \"A4\") {LIBRARY} {body})")
}

pub fn wire(kind: &str, a: (f64, f64), b: (f64, f64)) -> String {
    let uuid = id(&format!("{kind}{a:?}{b:?}"));
    format!(
        "({kind} (pts (xy {} {}) (xy {} {})) (uuid \"{uuid}\"))",
        a.0, a.1, b.0, b.1
    )
}

/// From a bus to the wire that carries one of its nets.
pub fn entry((x, y): (f64, f64), (across, down): (f64, f64)) -> String {
    let uuid = id(&format!("entry{x} {y}"));
    format!("(bus_entry (at {x} {y}) (size {across} {down}) (uuid \"{uuid}\"))")
}

pub fn label(kind: &str, text: &str, (x, y): (f64, f64)) -> String {
    let shape = if kind == "label" { "" } else { "(shape input)" };
    let uuid = id(&format!("{text}{x} {y}"));
    format!("({kind} \"{text}\" {shape} (at {x} {y} 0) (uuid \"{uuid}\"))")
}

/// With a reference for each path, which is made of the names of sheets.
pub fn symbol(name: &str, (x, y): (f64, f64), value: &str, uses: &[(&str, &str)]) -> String {
    let path = |names: &str| {
        names
            .split('/')
            .skip(1)
            .map(|n| format!("/{}", id(n)))
            .collect::<String>()
    };
    let uses: String = uses
        .iter()
        .map(|(p, r)| format!("(path \"{}\" (reference \"{r}\") (unit 1))", path(p)))
        .collect();
    let uuid = id(&format!("{value}{x} {y}"));
    format!(
        "(symbol (lib_id \"{name}\") (at {x} {y} 0) (unit 1) (on_board yes) (uuid \"{uuid}\")
          (property \"Reference\" \"?\" (at 0 0 0)) (property \"Value\" \"{value}\" (at 0 0 0))
          (instances (project \"t\" {uses})))"
    )
}

pub fn child(name: &str, file: &str, pins: &[(&str, (f64, f64))]) -> String {
    let pins: String = pins
        .iter()
        .map(|(n, (x, y))| {
            let uuid = id(&format!("pin{n}{x} {y}"));
            format!("(pin \"{n}\" input (at {x} {y} 180) (uuid \"{uuid}\"))")
        })
        .collect();
    let uuid = id(name);
    format!(
        "(sheet (at 100 100) (size 20 20) (uuid \"{uuid}\") (property \"Sheetname\" \"{name}\" (at 0 0 0))
          (property \"Sheetfile\" \"{file}\" (at 0 0 0)) {pins})"
    )
}

/// The top sheet `t.kicad_sch`, with `b.kicad_sch` below it.
pub fn written(top: &str, below: &str) -> Folder {
    let folder = Folder::new("small");
    std::fs::write(folder.0.join("t.kicad_sch"), sheet("top", top)).unwrap();
    std::fs::write(folder.0.join("b.kicad_sch"), sheet("below", below)).unwrap();
    folder
}

pub fn load(top: &str, below: &str) -> (Schematic, Nets) {
    let folder = written(top, below);
    let s = load_schematic(&folder.0.join("t.kicad_sch")).unwrap().schematic;
    let nets = Nets::build(&s);
    (s, nets)
}
