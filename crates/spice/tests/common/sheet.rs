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
        text += &symbol(at, part, &[(format!("/{TOP}"), part.reference)]);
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

/// Writes a project whose top sheet has `parts` and uses one other sheet twice, as `A` and `B`. That sheet holds
/// `inner`, each with its reference in `A` and in `B`, and its net `in` is `a` and `b` on the top sheet.
pub fn write_used_twice(name: &str, parts: &[Part], inner: &[(Part, [&str; 2])]) -> PathBuf {
    let path = write(name, parts, &[]);
    let mut text = std::fs::read_to_string(&path).unwrap();
    let end = text.find("  (sheet_instances").unwrap();
    text.insert_str(end, &(child("A", "a", 700) + &child("B", "b", 710)));
    std::fs::write(&path, text).unwrap();

    let mut text = format!(
        "(kicad_sch (version 20231120) (generator \"eeschema\")\n  (uuid \"{}\")\n  (paper \"A4\")\n",
        uuid(500)
    );
    text += LIBRARY;
    for (at, (part, references)) in inner.iter().enumerate() {
        let uses = [700, 710].map(|sheet| format!("/{TOP}/{}", uuid(sheet)));
        let uses: Vec<_> = uses.into_iter().zip(*references).collect();
        // Its labels are local ones, but for the one that leads to the sheet above.
        text += &symbol(at, part, &uses).replace("(label \"in\"", "(hierarchical_label \"in\" (shape input)");
    }
    std::fs::write(path.with_file_name("child.kicad_sch"), text + ")\n").unwrap();
    path
}

/// One use of `child.kicad_sch`, with a label on its pin.
fn child(name: &str, net: &str, number: usize) -> String {
    let y = 80 + 3 * (number - 700);
    let effects = "(effects (font (size 1.27 1.27)))";
    format!(
        "  (sheet (at 40 {y}) (size 20 10) (uuid \"{}\")\n    (property \"Sheetname\" \"{name}\" (at 40 {y} 0) {effects})\n    \
         (property \"Sheetfile\" \"child.kicad_sch\" (at 40 {y} 0) {effects})\n    \
         (pin \"in\" input (at 40 {pin} 180) {effects} (uuid \"{}\"))\n    \
         (instances (project \"test\" (path \"/{TOP}\" (page \"{number}\"))))\n  )\n  \
         (label \"{net}\" (at 40 {pin} 0) {effects} (uuid \"{}\"))\n",
        uuid(number),
        uuid(number + 1),
        uuid(number + 2),
        pin = y + 5,
    )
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

/// The symbol at `x = 20 + 20 * at` and labels on its pin ends, 3.81 mm above and below it. `uses` are the paths of
/// the uses of its sheet, with its reference on each.
fn symbol(at: usize, part: &Part, uses: &[(String, &str)]) -> String {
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
    let uses = uses.iter();
    let uses = uses.map(|(path, reference)| format!("(path \"{path}\" (reference \"{reference}\") (unit 1))"));
    let uses = uses.collect::<Vec<_>>().join(" ");
    text += &format!("    (instances (project \"test\" {uses}))\n  )\n");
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
