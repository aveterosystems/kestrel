//! Small sheets that hold every kind of thing, written out as KiCad would.
#![allow(dead_code)]

use ecad_model::Schematic;

#[path = "../../../kicad/tests/common/mod.rs"]
pub mod common;
pub use common::Folder;

const FONT: &str = "(effects (font (size 1.27 1.27)))";
const LINE: &str = "(stroke (width 0) (type default)) (fill (type none))";

fn pin(kind: &str, shape: &str, (x, y, angle): (f64, f64, u32), name: &str, number: &str) -> String {
    format!(
        "(pin {kind} {shape} (at {x} {y} {angle}) (length 2.54) (name \"{name}\" {FONT}) (number \"{number}\" {FONT}))"
    )
}

fn part(name: &str, more: &str, drawing: &str) -> String {
    format!(
        "(symbol \"t:{name}\" {more} (exclude_from_sim no) (in_bom yes) (on_board yes)
          (property \"Reference\" \"U\" (at 0 0 0) {FONT}) (property \"Value\" \"{name}\" (at 0 0 0) {FONT})
          (symbol \"{name}_1_1\" {drawing}))"
    )
}

/// Every way a pin can look, down the left of a box and, with names over the pins, down the right of another.
fn all_pins(side: f64, angle: u32) -> String {
    let shapes = [
        ("input", "line"),
        ("input", "inverted"),
        ("input", "clock"),
        ("input", "inverted_clock"),
        ("input", "input_low"),
        ("input", "clock_low"),
        ("output", "output_low"),
        ("input", "edge_clock_high"),
        ("passive", "non_logic"),
        ("no_connect", "line"),
    ];
    let pins = (0..).zip(shapes).map(|(i, (kind, shape))| {
        let y = 17.145 - 3.81 * i as f64;
        pin(kind, shape, (side, y, angle), &format!("P{i}"), &(i + 1).to_string())
    });
    pins.collect()
}

fn library() -> String {
    let flat = "(stroke (width 0.254) (type default)) (fill (type background))";
    let body = [
        format!("(rectangle (start -5.08 3.81) (end 5.08 -3.81) {flat})"),
        format!("(polyline (pts (xy -5.08 1.27) (xy -2.54 3.81)) {LINE})"),
        format!("(arc (start 2.54 -1.27) (mid 3.438 -1.642) (end 3.81 -2.54) {LINE})"),
        "(circle (center 3.81 2.54) (radius 0.5) (stroke (width 0) (type default)) (fill (type outline)))".into(),
        "(text \"Ab\" (at 0 0.3 0) (effects (font (size 1.8 1.8)) (justify left bottom)))".into(),
        pin("input", "inverted", (-7.62, 0.0, 0), "A", "1"),
        pin("output", "line", (7.62, 0.0, 180), "Q", "2"),
        pin("input", "clock", (0.0, 6.35, 270), "~{R}", "3"),
        pin("power_in", "line", (0.0, -6.35, 90), "V", "4"),
    ];
    let boxed = |x: f64| format!("(rectangle (start {x} 20.32) (end {} -20.32) {flat})", x + 10.16);
    let ends = |more: &str| {
        pin("passive", "line", (-5.08, 0.0, 0), "~", "1") + &pin("passive", "line", (5.08, 0.0, 180), "~", "2") + more
    };
    let hidden = "(pin_numbers (hide yes)) (pin_names (offset 0) (hide yes))";
    [
        part("Turned", "(pin_names (offset 0.508))", &body.concat()),
        part("Left", "(pin_names (offset 1.016))", &(boxed(0.0) + &all_pins(-2.54, 0))),
        part("Right", "(pin_names (offset 0))", &(boxed(-10.16) + &all_pins(2.54, 180))),
        part("R", hidden, &ends("(rectangle (start -2.54 1.016) (end 2.54 -1.016) (stroke (width 0.254) (type default)) (fill (type none)))")),
        part(
            "GND",
            "(power) (pin_numbers (hide yes)) (pin_names (offset 0) (hide yes))",
            &format!(
                "(polyline (pts (xy 0 0) (xy 0 -1.27) (xy 1.27 -1.27) (xy 0 -2.54) (xy -1.27 -1.27) (xy 0 -1.27)) {LINE})
                 (pin power_in line (at 0 0 270) (length 0) (name \"~\" {FONT}) (number \"1\" {FONT}))"
            ),
        ),
    ]
    .concat()
}

pub fn file(uuid: &str, body: &str) -> String {
    format!(
        "(kicad_sch (version 20250114) (generator \"eeschema\") (generator_version \"9.0\") (uuid \"{uuid}\")
          (paper \"User\" 200 160) (title_block (title \"Small sheet\") (rev \"B\") (company \"Nobody\"))
          (lib_symbols {}) {body} (sheet_instances (path \"/\" (page \"1\"))) (embedded_fonts no))",
        library()
    )
}

fn id() -> String {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("00000000-0000-4000-8000-{n:012x}")
}

const TOP: &str = "10000000-0000-4000-8000-000000000001";

/// `turn` is the angle, with ` (mirror x)` after its bracket where wanted. Fields come at places beside `at`.
pub fn symbol(part: &str, reference: &str, (x, y): (f64, f64), angle: u32, more: &str) -> String {
    let (dy, value) = match part {
        "Turned" => (8.5, 9.0),
        "Left" | "Right" => (23.0, 14.0),
        _ => (3.0, 0.0),
    };
    let hide = if reference.starts_with('#') { "(hide yes)" } else { "" };
    format!(
        "(symbol (lib_id \"t:{part}\") (at {x} {y} {angle}) {more} (unit 1) (exclude_from_sim no) (in_bom yes) (on_board yes)
          (uuid \"{}\") (property \"Reference\" \"{reference}\" (at {x} {} 0) {hide} {FONT})
          (property \"Value\" \"{part}\" (at {} {} 90) (effects (font (size 1.27 1.27)) (justify left)))
          (instances (project \"t\" (path \"/{TOP}\" (reference \"{reference}\") (unit 1)))))",
        id(),
        y - dy,
        x + value,
        if hide.is_empty() { y } else { y + 8.0 },
    )
}

pub fn wire(kind: &str, a: (f64, f64), b: (f64, f64)) -> String {
    format!(
        "({kind} (pts (xy {} {}) (xy {} {})) (stroke (width 0) (type default)) (uuid \"{}\"))",
        a.0,
        a.1,
        b.0,
        b.1,
        id()
    )
}

fn junction(x: f64, y: f64) -> String {
    format!(
        "(junction (at {x} {y}) (diameter 0) (color 0 0 0 0) (uuid \"{}\"))",
        id()
    )
}

pub fn label(kind: &str, text: &str, shape: &str, (x, y): (f64, f64), angle: u32) -> String {
    let shape = if shape.is_empty() {
        String::new()
    } else {
        format!("(shape {shape})")
    };
    let side = if angle < 180 { "left" } else { "right" };
    let v = if kind == "label" { " bottom" } else { "" };
    let long = if kind == "netclass_flag" { "(length 2.54)" } else { "" };
    format!(
        "({kind} \"{text}\" {long} {shape} (at {x} {y} {angle}) (effects (font (size 1.27 1.27)) (justify {side}{v})) (uuid \"{}\"))",
        id()
    )
}

const SHAPES: [&str; 5] = ["input", "output", "bidirectional", "tri_state", "passive"];

/// Symbols in all eight orientations.
pub fn turned() -> String {
    let all = (0..8).map(|i| {
        let at = (25.0 + 26.0 * (i % 4) as f64, 25.0 + 24.0 * (i / 4) as f64);
        let mirror = if i < 4 { "" } else { "(mirror x)" };
        symbol("Turned", &format!("U{}", i + 1), at, i % 4 * 90, mirror)
    });
    file(TOP, &all.collect::<String>())
}

pub fn pins() -> String {
    let all = [
        symbol("Left", "U1", (20.0, 40.0), 0, ""),
        symbol("Right", "U2", (60.0, 40.0), 0, ""),
        symbol("Left", "U3", (105.0, 45.0), 90, ""),
    ];
    file(TOP, &all.concat())
}

pub fn labels() -> String {
    let mut all = String::new();
    for (row, kind) in ["global_label", "hierarchical_label"].into_iter().enumerate() {
        for (i, shape) in SHAPES.into_iter().enumerate() {
            for turn in 0..4 {
                let (x, y) = (30.0 + 24.0 * i as f64, 25.0 + 22.0 * row as f64);
                let (dx, dy) = [(1.0, 0.0), (0.0, -1.0), (-1.0, 0.0), (0.0, 1.0)][turn];
                all += &label(kind, "~{A}g", shape, (x + 2.0 * dx, y + 2.0 * dy), turn as u32 * 90);
            }
        }
    }
    for (i, (kind, shape)) in [("label", ""), ("netclass_flag", "round")].into_iter().enumerate() {
        for turn in 0..4 {
            let at = (26.0 + 12.0 * turn as f64 + 60.0 * i as f64, 68.0);
            all += &label(kind, if i == 0 { "Local" } else { "" }, shape, at, turn * 90);
        }
    }
    file(TOP, &all)
}

/// Buses, their entries, overbars and other markup, a cross for no connection, and a part that is not fitted.
pub fn buses() -> String {
    let mut all = wire("bus", (30.0, 20.0), (30.0, 45.0)) + &wire("bus", (30.0, 45.0), (45.0, 45.0));
    all += &label("label", "D[0..3]", "", (30.0, 45.0), 0);
    all += &label("hierarchical_label", "D[0..3]", "input", (45.0, 45.0), 0);
    for i in 0..4 {
        let y = 22.0 + 5.0 * i as f64;
        all += &format!(
            "(bus_entry (at 30 {y}) (size 2.54 2.54) (stroke (width 0) (type default)) (uuid \"{}\"))",
            id()
        );
        all += &wire("wire", (32.54, y + 2.54), (45.0, y + 2.54));
        all += &label("label", &format!("D{i}"), "", (35.0, y + 2.54), 0);
    }
    all += &format!("(no_connect (at 45 24.54) (uuid \"{}\"))", id());
    all += &label("label", "~{RESET}", "", (60.0, 25.0), 0);
    all += &wire("wire", (60.0, 25.0), (75.0, 25.0));
    all += &format!(
        "(text \"V_{{CC}} is x^{{2}} ~{{A}}B\\nand a second line\" (exclude_from_sim no) (at 60 32 0)
           (effects (font (size 1.5 1.5)) (justify left bottom)) (uuid \"{}\"))",
        id()
    );
    all += &format!(
        "(text_box \"A box with words that go on to the next line\" (exclude_from_sim no) (at 60 36 0) (size 24 10)
           (margins 0.9525 0.9525 0.9525 0.9525) (stroke (width 0) (type dash)) (fill (type color) (color 255 220 120 0.4))
           (effects (font (size 1.27 1.27)) (justify left top)) (uuid \"{}\"))",
        id()
    );
    all += &symbol("R", "R1", (95.0, 25.0), 0, "")
        .replace("(on_board yes)\n          (uuid", "(on_board yes) (dnp yes) (uuid");
    file(TOP, &all)
}

/// A child sheet with a pin of each shape, on every side.
/// Every way a text can be drawn, with letters that few fonts have.
/// A table of three rows and columns with its first two cells merged and filled, and one that stands upright.
pub fn tables() -> String {
    let cell = |words: &str, (x, y, angle): (f64, f64, u32), (wide, high): (f64, f64), more: &str| {
        format!(
            "(table_cell \"{words}\" (exclude_from_sim no) (at {x} {y} {angle}) (size {wide} {high})
               (margins 0.95 0.95 0.95 0.95) {more} (effects (font (size 1.27 1.27)) (justify left)) (uuid \"{}\"))",
            id()
        )
    };
    let table = |columns: u32, border: &str, rows: &str, widths: &str, heights: &str, cells: &str| {
        format!(
            "(table (column_count {columns}) (border (external yes) (header yes) (stroke {border}))
               (separators (rows {rows}) (cols yes) (stroke (width 0) (type dash))) (column_widths {widths})
               (row_heights {heights}) (uuid \"{}\") (cells {cells}))",
            id()
        )
    };
    let (plain, filled) = (
        "(span 1 1) (fill (type none))",
        "(span 2 1) (fill (type color) (color 200 80 0 0.5))",
    );
    let level = [
        cell("Supplies", (20.0, 20.0, 0), (40.0, 5.0), filled),
        cell("", (40.0, 20.0, 0), (20.0, 5.0), "(span 0 0) (fill (type none))"),
        cell("Amps", (60.0, 20.0, 0), (20.0, 5.0), plain),
        cell("5 V", (20.0, 25.0, 0), (20.0, 5.0), plain),
        cell("USB", (40.0, 25.0, 0), (20.0, 5.0), plain),
        cell("0.5", (60.0, 25.0, 0), (20.0, 5.0), plain),
        cell("Two words", (20.0, 30.0, 0), (20.0, 5.0), plain),
        cell("", (40.0, 30.0, 0), (20.0, 5.0), plain),
        cell("", (60.0, 30.0, 0), (20.0, 5.0), plain),
    ];
    let upright = [
        cell("Up", (90.0, 40.0, 90), (5.0, -20.0), plain),
        cell("", (95.0, 40.0, 90), (5.0, -20.0), plain),
    ];
    let level = table(
        3,
        "(width 0.4) (type solid)",
        "yes",
        "20 20 20",
        "5 5 5",
        &level.concat(),
    );
    let upright = table(1, "(width 0) (type solid)", "no", "20", "5 5", &upright.concat());
    file(TOP, &(level + &upright))
}

pub fn letters() -> String {
    let text = |words: &str, (x, y, angle): (f64, f64, u32), size: &str, more: &str| {
        format!(
            "(text \"{words}\" (exclude_from_sim no) (at {x} {y} {angle})
               (effects (font (size {size}) {more}) (justify left bottom)) (uuid \"{}\"))",
            id()
        )
    };
    let all = [
        text("The quick brown fox 0123456789", (20.0, 25.0, 0), "2 2", ""),
        text("Bold ~{RESET} and ~{bold}", (20.0, 30.0, 0), "2 2", "bold"),
        text("Italic, V_{CC} + x^{2} = ~{A}B", (20.0, 35.0, 0), "2 2", "italic"),
        text("R ≤ 10 kΩ ±5 %, 4.7 μF ⌀8 ⏚ до 電源 end", (20.0, 40.0, 0), "2 2", ""),
        text("Bold ⌀8 до 電源 end", (20.0, 45.0, 0), "2 2", "bold"),
        text("Twice as wide", (20.0, 50.0, 0), "2 4", ""),
        text("Half as wide", (60.0, 50.0, 0), "2 1", ""),
        text("A thin pen", (20.0, 55.0, 0), "2 2", "(thickness 0.05)"),
        text("A thick pen", (45.0, 55.0, 0), "2 2", "(thickness 0.5)"),
        text("Three\\nlines of\\ndifferent widths", (90.0, 32.0, 0), "2 2", ""),
        text("upwards ~{UP}", (86.0, 58.0, 90), "2 2", ""),
        text("WWWWWW@@@", (90.0, 40.0, 0), "2 2", ""),
        text("a\\tb\\tcolumn", (90.0, 45.0, 0), "2 2", ""),
        text("AVAToWA fi {slash} “x”", (90.0, 50.0, 0), "2 2", ""),
        label("global_label", "~{GLOBAL}", "input", (90.0, 56.0), 0),
        label("global_label", "g_bold_WWW", "output", (125.0, 56.0), 180),
    ];
    file(TOP, &all.concat())
}

pub fn child() -> String {
    let mut pins = String::new();
    for (i, shape) in SHAPES.into_iter().enumerate() {
        let by = 5.0 * i as f64;
        for (side, at, angle) in [
            ("L", (20.0, 25.0 + by), 180),
            ("R", (60.0, 25.0 + by), 0),
            ("T", (30.0 + by, 20.0), 90),
            ("B", (30.0 + by, 50.0), 270),
        ] {
            let justify = if angle == 180 || angle == 90 {
                if angle == 180 { "left" } else { "right" }
            } else if angle == 0 {
                "right"
            } else {
                "left"
            };
            pins += &format!(
                "(pin \"{side}{i}\" {shape} (at {} {} {angle}) (uuid \"{}\") (effects (font (size 1.27 1.27)) (justify {justify})))",
                at.0,
                at.1,
                id()
            );
        }
    }
    file(
        TOP,
        &format!(
            "(sheet (at 20 20) (size 40 30) (exclude_from_sim no) (in_bom yes) (on_board yes) (dnp no)
               (stroke (width 0) (type solid)) (fill (color 0 0 0 0)) (uuid \"{}\")
               (property \"Sheetname\" \"Child\" (at 20 19 0) (effects (font (size 1.27 1.27)) (justify left bottom)))
               (property \"Sheetfile\" \"c.kicad_sch\" (at 20 51 0) (effects (font (size 1.27 1.27)) (justify left top)))
               {pins} (instances (project \"t\" (path \"/{TOP}\" (page \"2\")))))",
            id()
        ),
    )
}

/// One net, IN, from R1 past a junction to R2, a label and a power symbol, and another beside it.
/// The wire runs from (20, 20) to (60, 20), with a branch down at 40.
pub fn net() -> String {
    let all = [
        symbol("R", "R1", (14.92, 20.0), 0, ""),
        symbol("R", "R2", (65.08, 20.0), 0, ""),
        symbol("R", "R3", (40.0, 45.08), 90, ""),
        wire("wire", (20.0, 20.0), (60.0, 20.0)),
        wire("wire", (40.0, 20.0), (40.0, 40.0)),
        junction(40.0, 20.0),
        label("label", "IN", "", (24.0, 20.0), 0),
        label("global_label", "FAR", "output", (55.0, 30.0), 0),
        wire("wire", (55.0, 30.0), (45.0, 30.0)),
        symbol("GND", "#PWR1", (40.0, 50.16), 0, ""),
    ];
    file(TOP, &all.concat())
}

/// Every one of them, by name.
pub fn all() -> [(&'static str, String); 6] {
    [
        ("symbols-turned", turned()),
        ("symbol-pins", pins()),
        ("labels", labels()),
        ("buses-and-marks", buses()),
        ("child-sheet", child()),
        ("net", net()),
    ]
}

/// Writes a sheet, and its child, to a folder.
pub fn write(folder: &Folder, text: &str) -> std::path::PathBuf {
    let top = folder.0.join("t.kicad_sch");
    std::fs::write(&top, text).unwrap();
    let mut ports = String::new();
    for (i, shape) in SHAPES.into_iter().enumerate() {
        for (k, side) in ["L", "R", "T", "B"].into_iter().enumerate() {
            let at = (20.0 + 20.0 * k as f64, 20.0 + 5.0 * i as f64);
            ports += &label("hierarchical_label", &format!("{side}{i}"), shape, at, 0);
        }
    }
    let below = file("20000000-0000-4000-8000-000000000001", &ports);
    std::fs::write(folder.0.join("c.kicad_sch"), below).unwrap();
    top
}

pub fn load(text: &str) -> Schematic {
    let folder = Folder::new("sheet");
    ecad_kicad::load_schematic(&write(&folder, text)).unwrap().schematic
}
