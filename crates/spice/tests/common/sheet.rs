//! Small schematics of two-pin parts in a row, written as KiCad files, for circuits whose answers
//! are known exactly. Each pin end carries a label naming its net; `0` is ground.

use std::path::PathBuf;

/// A part with two pins: pin 1 on the first net, pin 2 on the second.
pub struct Part<'a> {
    pub reference: &'a str,
    pub value: &'a str,
    pub nets: [&'a str; 2],
    /// More fields, such as `Sim.Type`.
    pub fields: &'a [(&'a str, &'a str)],
}

/// Writes the parts and `directives` as texts into `<name>/<name>.kicad_sch` in a fresh folder.
pub fn write(name: &str, parts: &[Part], directives: &[&str]) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ecad-spice-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{name}.kicad_sch"));
    let mut text =
        format!("(kicad_sch (version 20231120) (generator \"eeschema\")\n  (uuid \"{TOP}\")\n  (paper \"A4\")\n");
    text += LIBRARY;
    for (at, part) in parts.iter().enumerate() {
        text += &symbol(at, part);
    }
    for (at, directive) in directives.iter().enumerate() {
        let y = 150 + 10 * at;
        text += &format!(
            "  (text \"{directive}\" (at 20 {y} 0) (effects (font (size 1.27 1.27))) (uuid \"{}\"))\n",
            uuid(900 + at)
        );
    }
    text += "  (sheet_instances (path \"/\" (page \"1\")))\n)\n";
    std::fs::write(&path, text).unwrap();
    path
}

const TOP: &str = "00000000-0000-0000-0000-000000000001";

const LIBRARY: &str = r#"  (lib_symbols
    (symbol "Test:Two" (pin_numbers hide) (in_bom yes) (on_board yes)
      (property "Reference" "X" (at 0 0 0) (effects (font (size 1.27 1.27))))
      (property "Value" "" (at 0 0 0) (effects (font (size 1.27 1.27))))
      (symbol "Two_1_1"
        (pin passive line (at 0 3.81 270) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))
        (pin passive line (at 0 -3.81 90) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "2" (effects (font (size 1.27 1.27)))))
      )
    )
  )
"#;

/// The symbol at `x = 20 + 20 * at` and labels on its pin ends, 3.81 mm above and below it.
fn symbol(at: usize, part: &Part) -> String {
    let x = 20 + 20 * at;
    let property = |name: &str, value: &str| {
        format!("    (property \"{name}\" \"{value}\" (at {x} 50 0) (effects (font (size 1.27 1.27)) hide))\n")
    };
    let mut text = format!(
        "  (symbol (lib_id \"Test:Two\") (at {x} 50 0) (unit 1) (in_bom yes) (on_board yes) (uuid \"{}\")\n",
        uuid(at)
    );
    text += &property("Reference", part.reference);
    text += &property("Value", part.value);
    for (name, value) in part.fields {
        text += &property(name, &value.replace('"', "\\\""));
    }
    text += &format!(
        "    (instances (project \"test\" (path \"/{TOP}\" (reference \"{}\") (unit 1))))\n  )\n",
        part.reference
    );
    for (pin, y) in [(0, "46.19"), (1, "53.81")] {
        let name = part.nets[pin];
        text += &format!(
            "  (label \"{name}\" (at {x} {y} 0) (effects (font (size 1.27 1.27))) (uuid \"{}\"))\n",
            uuid(100 + 2 * at + pin)
        );
    }
    text
}

fn uuid(n: usize) -> String {
    format!("00000000-0000-0000-0000-{:012}", n + 10)
}
