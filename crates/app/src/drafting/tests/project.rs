//! A small project of two sheets, in a folder of its own that goes away with the test.
//!
//! On the first, R1 and R2 divide +5V, and what is between them, MID, goes to the sheet Below. There C1 takes it to
//! ground.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use ecad_model::Schematic;

pub(super) struct Project(pub PathBuf);

impl Project {
    pub fn new() -> Self {
        let project = Self::empty();
        project.write("t.kicad_pro", "{}");
        project.write("t.kicad_sch", &top());
        project.write("below.kicad_sch", &below());
        project
    }

    /// Only the folder.
    pub fn empty() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("ecad-drafting-{}-{number}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    pub fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }

    pub fn path(&self) -> PathBuf {
        self.0.join("t.kicad_sch")
    }

    /// What the files hold now.
    pub fn saved(&self) -> Schematic {
        ecad_kicad::load_schematic(&self.path()).unwrap().schematic
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const TOP: &str = "10000000-0000-4000-8000-000000000001";
const CHILD: &str = "10000000-0000-4000-8000-000000000002";

fn top() -> String {
    let parts = [
        symbol("Own:R", "R1", "10k", 3, (50.8, 50.8), &format!("/{TOP}")),
        symbol("Own:R", "R2", "22k", 4, (50.8, 66.04), &format!("/{TOP}")),
        symbol("Own:+5V", "#PWR01", "+5V", 5, (50.8, 46.99), &format!("/{TOP}")),
        symbol("Own:GND", "#PWR02", "GND", 6, (50.8, 69.85), &format!("/{TOP}")),
    ]
    .concat();
    let wires = [
        wire(7, (50.8, 54.61), (50.8, 58.42)),
        wire(8, (50.8, 58.42), (50.8, 62.23)),
        wire(9, (50.8, 58.42), (101.6, 58.42)),
    ]
    .concat();
    format!(
        r#"(kicad_sch (version 20250114) (generator "eeschema") (generator_version "9.0") (uuid "{TOP}") (paper "A4")
        (lib_symbols {} {} {}) {parts} {wires}
        (junction (at 50.8 58.42) (diameter 0) (color 0 0 0 0) (uuid "{}"))
        (label "MID" (at 63.5 58.42 0) {LOOK} (uuid "{}"))
        (sheet (at 101.6 50.8) (size 25.4 20.32) (exclude_from_sim no) (in_bom yes) (on_board yes) (dnp no)
            (stroke (width 0.1524) (type solid)) (fill (color 0 0 0 0)) (uuid "{CHILD}")
            (property "Sheetname" "Below" (at 101.6 50.0884 0) {LOOK})
            (property "Sheetfile" "below.kicad_sch" (at 101.6 71.7046 0) {LOOK})
            (pin "IN" input (at 101.6 58.42 180) (uuid "{}") {LOOK})
            (instances (project "t" (path "/{TOP}" (page "2")))))
        (sheet_instances (path "/" (page "1"))) (embedded_fonts no))"#,
        two_pins("R"),
        power("+5V", -1),
        power("GND", 1),
        uuid(10),
        uuid(11),
        uuid(12),
    )
}

fn below() -> String {
    let path = format!("/{TOP}/{CHILD}");
    format!(
        r#"(kicad_sch (version 20250114) (generator "eeschema") (generator_version "9.0") (uuid "{}") (paper "A4")
        (lib_symbols {} {}) {} {}
        (hierarchical_label "IN" (shape input) (at 50.8 50.8 90) {LOOK} (uuid "{}")) (embedded_fonts no))"#,
        uuid(20),
        two_pins("C"),
        power("GND", 1),
        symbol("Own:C", "C1", "100n", 21, (50.8, 54.61), &path),
        symbol("Own:GND", "#PWR03", "GND", 22, (50.8, 58.42), &path),
        uuid(23),
    )
}

const LOOK: &str = "(effects (font (size 1.27 1.27)))";

fn uuid(n: u32) -> String {
    format!("10000000-0000-4000-8000-{n:012}")
}

fn wire(n: u32, from: (f64, f64), to: (f64, f64)) -> String {
    let ((a, b), (c, d)) = (from, to);
    format!(
        r#"(wire (pts (xy {a} {b}) (xy {c} {d})) (stroke (width 0) (type default)) (uuid "{}"))"#,
        uuid(n)
    )
}

/// A part with one pin above it and one below, each three steps from its middle.
pub(super) fn two_pins(name: &str) -> String {
    let pin = |number: u32, y: f64, angle: u32| {
        format!(r#"(pin passive line (at 0 {y} {angle}) (length 1.27) (name "~" {LOOK}) (number "{number}" {LOOK}))"#)
    };
    format!(
        r#"(symbol "Own:{name}" (exclude_from_sim no) (in_bom yes) (on_board yes)
            (property "Reference" "{name}" (at 2.54 0 0) {LOOK}) (property "Value" "{name}" (at -2.54 0 0) {LOOK})
            (property "Footprint" "" (at 0 0 0) (hide yes) {LOOK})
            (symbol "{name}_1_1" (rectangle (start -1.016 2.54) (end 1.016 -2.54) (stroke (width 0.254) (type default))
                (fill (type none))) {} {}))"#,
        pin(1, 3.81, 270),
        pin(2, -3.81, 90),
    )
}

/// A power symbol that hangs down or stands up from its pin.
fn power(name: &str, down: i32) -> String {
    format!(
        r##"(symbol "Own:{name}" (power) (pin_names (offset 0)) (exclude_from_sim no) (in_bom yes) (on_board yes)
            (property "Reference" "#PWR" (at 0 0 0) (hide yes) {LOOK})
            (property "Value" "{name}" (at 0 {0} 0) {LOOK})
            (symbol "{name}_1_1" (polyline (pts (xy -1.27 {1}) (xy 1.27 {1})) (stroke (width 0) (type default))
                (fill (type none))) (pin power_in line (at 0 0 90) (length 0) (name "~" {LOOK}) (number "1" {LOOK}))))"##,
        -3.81 * f64::from(down),
        -1.27 * f64::from(down),
    )
}

fn symbol(def: &str, reference: &str, value: &str, n: u32, (x, y): (f64, f64), path: &str) -> String {
    let hide = if reference.starts_with('#') { "(hide yes)" } else { "" };
    format!(
        r#"(symbol (lib_id "{def}") (at {x} {y} 0) (unit 1) (exclude_from_sim no) (in_bom yes) (on_board yes) (dnp no)
            (uuid "{}") (property "Reference" "{reference}" (at {} {y} 0) {hide} {LOOK})
            (property "Value" "{value}" (at {} {y} 0) {LOOK}) (property "Footprint" "" (at {x} {y} 0) (hide yes) {LOOK})
            (instances (project "t" (path "{path}" (reference "{reference}") (unit 1)))))"#,
        uuid(n),
        x + 2.54,
        x - 5.08,
    )
}
