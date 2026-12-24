//! The rules one at a time, on sheets small enough to work out by hand.

use ecad_kicad::load_schematic;
use ecad_model::Schematic;
use ecad_nets::{Item, Nets, Owner, Page};

#[path = "../../kicad/tests/common/mod.rs"]
mod common;
use common::Folder;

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

/// The top sheet has the uuid `top`, and a child sheet named N the uuid N.
fn sheet(uuid: &str, body: &str) -> String {
    format!("(kicad_sch (version 20250114) (generator \"eeschema\") (uuid \"{uuid}\") (paper \"A4\") {LIBRARY} {body})")
}

fn wire(kind: &str, a: (f64, f64), b: (f64, f64)) -> String {
    format!("({kind} (pts (xy {} {}) (xy {} {})) (uuid \"w\"))", a.0, a.1, b.0, b.1)
}

fn label(kind: &str, text: &str, (x, y): (f64, f64)) -> String {
    let shape = if kind == "label" { "" } else { "(shape input)" };
    format!("({kind} \"{text}\" {shape} (at {x} {y} 0) (uuid \"l\"))")
}

/// With a reference for each path.
fn symbol(id: &str, (x, y): (f64, f64), value: &str, uses: &[(&str, &str)]) -> String {
    let uses: String = uses
        .iter()
        .map(|(p, r)| format!("(path \"{p}\" (reference \"{r}\") (unit 1))"))
        .collect();
    format!(
        "(symbol (lib_id \"{id}\") (at {x} {y} 0) (unit 1) (on_board yes) (uuid \"{value}{x}{y}\")
          (property \"Reference\" \"?\" (at 0 0 0)) (property \"Value\" \"{value}\" (at 0 0 0))
          (instances (project \"t\" {uses})))"
    )
}

fn child(name: &str, file: &str, pins: &[(&str, (f64, f64))]) -> String {
    let pins: String = pins
        .iter()
        .map(|(n, (x, y))| format!("(pin \"{n}\" input (at {x} {y} 180) (uuid \"p\"))"))
        .collect();
    format!(
        "(sheet (at 100 100) (size 20 20) (uuid \"{name}\") (property \"Sheetname\" \"{name}\" (at 0 0 0))
          (property \"Sheetfile\" \"{file}\" (at 0 0 0)) {pins})"
    )
}

fn load(top: &str, below: &str) -> (Schematic, Nets) {
    let folder = Folder::new("small");
    std::fs::write(folder.0.join("t.kicad_sch"), sheet("top", top)).unwrap();
    std::fs::write(folder.0.join("b.kicad_sch"), sheet("below", below)).unwrap();
    let s = load_schematic(&folder.0.join("t.kicad_sch")).unwrap().schematic;
    let nets = Nets::build(&s);
    (s, nets)
}

/// The name of the net a pin is on.
fn on(s: &Schematic, nets: &Nets, reference: &str, pin: u32) -> String {
    let found = (0..s.instances.len()).find_map(|i| {
        let page = Page::new(s, i).unwrap();
        let k = page
            .sheet()
            .symbols
            .iter()
            .position(|y| page.reference(y) == reference)?;
        nets.net(i, Item::Pin(k as u32, pin - 1))
    });
    nets.name(found.unwrap()).to_owned()
}

#[test]
fn wires_join_at_ends_and_junctions_but_not_where_they_cross() {
    let r = |n: &str, at| symbol("R", at, "1k", &[("/top", n)]);
    let base = [
        // R1's right pin is at 52.54, 50.
        r("R1", (50.0, 50.0)),
        r("R2", (70.0, 50.0)),
        r("R3", (62.54, 70.0)),
        wire("wire", (52.54, 50.0), (67.46, 50.0)),
        wire("wire", (60.0, 40.0), (60.0, 70.0)),
    ]
    .concat();
    let (s, n) = load(&base, "");
    assert_eq!(
        [on(&s, &n, "R1", 2), on(&s, &n, "R2", 1)],
        ["Net-(R1-Pad2)", "Net-(R1-Pad2)"]
    );
    assert_eq!(on(&s, &n, "R3", 1), "unconnected-(R3-Pad1)");
    assert_eq!(on(&s, &n, "R1", 1), "unconnected-(R1-Pad1)");
    let (s, n) = load(
        &(base + "(junction (at 60 50) (diameter 0) (color 0 0 0 0) (uuid \"j\"))"),
        "",
    );
    assert_eq!(on(&s, &n, "R3", 1), "Net-(R1-Pad2)");
}

#[test]
fn global_names_go_before_power_and_power_before_local() {
    let at = (52.54, 50.0);
    let all = |extra: &[String]| {
        let r = symbol("R", (50.0, 50.0), "1k", &[("/top", "R1")]);
        let (s, n) = load(&(r + &wire("wire", at, (60.0, 50.0)) + &extra.concat()), "");
        on(&s, &n, "R1", 2)
    };
    let (local, power, global) = (
        label("label", "A", (55.0, 50.0)),
        symbol("GND", (60.0, 50.0), "GND", &[("/top", "#PWR1")]),
        label("global_label", "Z", at),
    );
    assert_eq!(all(std::slice::from_ref(&local)), "/A");
    assert_eq!(all(&[local.clone(), power.clone()]), "GND");
    assert_eq!(all(&[local, power, global]), "Z");
}

#[test]
fn a_local_power_symbol_names_only_its_own_sheet() {
    let one = |r: &str, path: &str| {
        symbol("R", (50.0, 50.0), "1k", &[(path, r)]) + &symbol("HERE", (52.54, 50.0), "V", &[(path, "#PWR1")])
    };
    let top = child("one", "b.kicad_sch", &[]) + &one("R1", "/top") + &label("label", "A", (52.54, 50.0));
    let (s, n) = load(&top, &one("R2", "/top/one"));
    assert_eq!([on(&s, &n, "R1", 2), on(&s, &n, "R2", 2)], ["/V", "/one/V"]);
}

#[test]
fn a_part_can_join_its_own_pins() {
    let (s, n) = load(&symbol("JP", (50.0, 50.0), "JP", &[("/top", "JP1")]), "");
    let net = |pin| on(&s, &n, "JP1", pin);
    assert_eq!(net(1), net(4));
    assert_eq!(net(2), net(3));
    assert_ne!(net(1), net(2));
}

#[test]
fn a_pin_does_what_was_chosen_for_it() {
    let with = |function: &str| {
        let chosen = format!("(pin \"1\" (alternate \"{function}\")) (instances");
        let mcu = symbol("MCU", (50.0, 50.0), "MCU", &[("/top", "U1")]).replace("(instances", &chosen);
        let r = symbol("R", (52.54, 50.0), "1k", &[("/top", "R1")]);
        let (s, n) = load(&(r + &mcu), "");
        let sheet = &s.sheets[0];
        let pin = ecad_nets::pins(sheet, &sheet.symbols[1], 1).next().unwrap();
        (pin.name.to_string(), pin.kind, on(&s, &n, "R1", 1), on(&s, &n, "U1", 1))
    };
    use ecad_model::PinKind::*;
    let net = || "Net-(U1-PA1)".to_string();
    assert_eq!(with("TX"), ("TX".into(), Output, net(), net()));
    assert_eq!(with("nobody"), ("PA1".into(), Input, net(), net()));
    // A pin that joins nothing keeps the name the library gives it.
    let alone = || "unconnected-(R1-Pad1)".to_string();
    assert_eq!(
        with("NC"),
        ("NC".into(), NoConnect, alone(), "unconnected-(U1-PA1-Pad1)".into())
    );
}

#[test]
fn groups_say_what_joins_on_one_sheet_and_which_buses_carry_it() {
    let top = [
        wire("bus", (80.0, 110.0), (100.0, 110.0)),
        label("label", "D[0..1]", (85.0, 110.0)),
        "(bus_entry (at 80 110) (size -2.54 -2.54) (uuid \"e\"))".into(),
        label("label", "D1", (77.46, 107.46)),
        wire("wire", (10.0, 10.0), (20.0, 10.0)),
    ];
    let (_, n) = load(&top.concat(), "");
    let group = |name: &str| &n.groups()[n.groups_of(n.named(name).unwrap())[0] as usize];
    let (bus, wire) = (group("/D[0..1]"), group("/D1"));
    assert!(bus.bus && !wire.bus);
    assert_eq!(wire.driver, Some(Item::Label(1)));
    assert_eq!(wire.buses, n.groups_of(bus.net));
    assert_eq!(
        (&bus.members[..], &*wire.local),
        (&["D0".into(), "D1".into()][..], "D1")
    );
    assert_eq!(wire.names, [(Item::Label(1), "D1".to_string())]);
    let loose = n.groups().iter().find(|g| g.driver.is_none()).unwrap();
    assert_eq!(loose.items, [Item::Wire(1)]);
}

#[test]
fn a_sheet_used_twice_has_nets_of_its_own_each_time() {
    let top = [
        child("one", "b.kicad_sch", &[("IN", (100.0, 110.0))]),
        child("two", "b.kicad_sch", &[]),
        symbol("R", (90.0, 110.0), "1k", &[("/top", "R1")]),
        wire("wire", (92.54, 110.0), (100.0, 110.0)),
        label("label", "FEED", (95.0, 110.0)),
    ];
    let below = [
        symbol("R", (50.0, 50.0), "1k", &[("/top/one", "R2"), ("/top/two", "R3")]),
        label("hierarchical_label", "IN", (47.46, 50.0)),
        label("label", "X", (52.54, 50.0)),
    ];
    let (s, n) = load(&top.concat(), &below.concat());
    assert_eq!([on(&s, &n, "R1", 2), on(&s, &n, "R2", 1)], ["/FEED", "/FEED"]);
    assert_eq!([on(&s, &n, "R2", 2), on(&s, &n, "R3", 2)], ["/one/X", "/two/X"]);
    let feed = n.named("/FEED").unwrap();
    let mut sheets: Vec<u32> = n.items(feed).iter().map(|i| i.0).collect();
    sheets.dedup();
    assert_eq!(sheets.len(), 2, "lights on both sheets");
}

#[test]
fn a_bus_carries_its_members_to_the_sheet_below() {
    let top = [
        child("one", "b.kicad_sch", &[("D[0..1]", (100.0, 110.0))]),
        wire("bus", (80.0, 110.0), (100.0, 110.0)),
        label("label", "D[0..1]", (85.0, 110.0)),
        "(bus_entry (at 80 110) (size -2.54 -2.54) (uuid \"e\"))".into(),
        wire("wire", (72.54, 107.46), (77.46, 107.46)),
        label("label", "D1", (75.0, 107.46)),
        symbol("R", (70.0, 107.46), "1k", &[("/top", "R1")]),
    ];
    let below = [
        wire("bus", (50.0, 50.0), (60.0, 50.0)),
        label("hierarchical_label", "D[0..1]", (50.0, 50.0)),
        "(bus_entry (at 60 50) (size 2.54 -2.54) (uuid \"e\"))".into(),
        wire("wire", (62.54, 47.46), (67.46, 47.46)),
        label("label", "D1", (65.0, 47.46)),
        symbol("R", (70.0, 47.46), "1k", &[("/top/one", "R2")]),
    ];
    let (s, n) = load(&top.concat(), &below.concat());
    assert_eq!([on(&s, &n, "R1", 2), on(&s, &n, "R2", 1)], ["/D1", "/D1"]);
    let bus = n.named("/D[0..1]").unwrap();
    assert!(n.members(bus).contains(&n.named("/D1").unwrap()));
}

#[test]
fn texts_say_what_is_true_of_their_own_use_of_the_sheet() {
    let below = symbol("R", (50.0, 50.0), "1k", &[("/top/one", "R2"), ("/top/two", "R3")])
        + &label("label", "X", (52.54, 50.0));
    let top = child("one", "b.kicad_sch", &[]) + &child("two", "b.kicad_sch", &[]);
    let (s, n) = load(&top, &below);
    let said: Vec<_> = [1, 2]
        .map(|i| {
            let page = Page {
                nets: Some(&n),
                ..Page::new(&s, i).unwrap()
            };
            let text = "${REFERENCE} ${VALUE} ${SHEETNAME} ${NET_NAME(2)} ${NOBODY} ${#}/${##}";
            page.shown(Owner::Symbol(0), text).into_owned()
        })
        .to_vec();
    let page = |i: usize| &s.instances[i].page;
    assert_eq!(said[0], format!("R2 1k one /one/X ${{NOBODY}} {}/3", page(1)));
    assert_eq!(said[1], format!("R3 1k two /two/X ${{NOBODY}} {}/3", page(2)));
}
