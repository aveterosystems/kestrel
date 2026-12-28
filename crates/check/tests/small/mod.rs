//! Sheets and boards small enough to work out by hand, written as KiCad would.

// Each test has its own need of this.
#![allow(dead_code)]

use ecad_kicad::load_schematic;
use ecad_model::Schematic;
use ecad_nets::Nets;

use crate::common::Folder;

/// A resistor `R` with pins 2.54 mm to the left and right, one pin of each of a few kinds, a part
/// of two units, a TVS diode with its cathode on the left, and power symbols.
const LIBRARY: &str = r##"(lib_symbols
  (symbol "R" (property "Reference" "R") (property "ki_fp_filters" "R_*") (symbol "R_1_1"
    (pin passive line (at -2.54 0 0) (length 1.27) (name "~") (number "1"))
    (pin passive line (at 2.54 0 180) (length 1.27) (name "~") (number "2"))))
  (symbol "OUT" (property "Reference" "U") (symbol "OUT_1_1"
    (pin output line (at 0 0 0) (length 0) (name "Q") (number "1"))))
  (symbol "IN" (property "Reference" "U") (symbol "IN_1_1"
    (pin input line (at 0 0 0) (length 0) (name "D") (number "1"))))
  (symbol "SUPPLIED" (property "Reference" "U") (symbol "SUPPLIED_1_1"
    (pin power_in line (at 0 0 0) (length 0) (name "VDD") (number "1"))))
  (symbol "TWO" (property "Reference" "U")
    (symbol "TWO_1_1" (pin input line (at 0 0 0) (length 0) (name "A") (number "1")))
    (symbol "TWO_2_1" (pin input line (at 0 0 0) (length 0) (name "B") (number "2"))))
  (symbol "TVS" (property "Reference" "D") (symbol "TVS_0_1"
    (polyline (pts (xy -0.762 1.27) (xy -1.27 1.27) (xy -1.27 -1.27)))
    (polyline (pts (xy 1.27 1.27) (xy 1.27 -1.27) (xy -1.27 0) (xy 1.27 1.27)))) (symbol "TVS_1_1"
    (pin passive line (at -3.81 0 0) (length 2.54) (name "A1") (number "1"))
    (pin passive line (at 3.81 0 180) (length 2.54) (name "A2") (number "2"))))
  (symbol "GND" (power) (property "Reference" "#PWR") (symbol "GND_1_1"
    (pin power_in line (at 0 0 90) (length 0) (name "GND") (number "1")))))"##;

/// A symbol to place.
pub struct Placed<'a> {
    pub id: &'a str,
    pub reference: &'a str,
    pub at: (f64, f64),
    pub unit: u32,
    /// Further properties and flags, as in the file.
    pub more: &'a str,
}

/// A symbol whose uuid is its reference and unit.
pub fn symbol(p: &Placed) -> String {
    let Placed {
        id,
        reference,
        at: (x, y),
        unit,
        more,
    } = p;
    let value = if more.contains("\"Value\"") {
        String::new()
    } else {
        property("Value", id)
    };
    format!(
        "(symbol (lib_id \"{id}\") (at {x} {y} 0) (unit {unit}) (uuid \"{reference}-{unit}\")
          {} {value} {more} (instances (project \"t\"
          (path \"/top\" (reference \"{reference}\") (unit {unit})))))",
        property("Reference", reference)
    )
}

/// The same with nothing special.
pub fn part(id: &str, reference: &str, at: (f64, f64)) -> String {
    symbol(&Placed {
        id,
        reference,
        at,
        unit: 1,
        more: "",
    })
}

pub fn property(name: &str, value: &str) -> String {
    format!("(property \"{name}\" \"{value}\" (at 0 0 0))")
}

pub fn wire(a: (f64, f64), b: (f64, f64)) -> String {
    format!("(wire (pts (xy {} {}) (xy {} {})) (uuid \"w\"))", a.0, a.1, b.0, b.1)
}

pub fn label(kind: &str, text: &str, (x, y): (f64, f64)) -> String {
    let shape = if kind == "label" { "" } else { "(shape input)" };
    format!("({kind} \"{text}\" {shape} (at {x} {y} 0) (uuid \"l\"))")
}

pub fn schematic(items: &[String]) -> (Schematic, Nets) {
    let folder = Folder::new("small");
    schematic_in(&folder, items);
    let schematic = load_schematic(&folder.0.join("t.kicad_sch")).unwrap().schematic;
    let nets = Nets::build(&schematic);
    (schematic, nets)
}

/// Writes such a sheet into a folder, as `t.kicad_sch`.
pub fn schematic_in(folder: &Folder, items: &[String]) {
    let items = items.concat();
    let text = format!(
        "(kicad_sch (version 20250114) (generator \"eeschema\") (uuid \"top\") (paper \"A4\") {LIBRARY} {items})"
    );
    std::fs::write(folder.0.join("t.kicad_sch"), text).unwrap();
}
