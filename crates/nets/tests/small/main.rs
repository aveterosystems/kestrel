//! The rules one at a time, on sheets small enough to work out by hand.
//!
//! `files` writes the sheets, and `by_name` asks KiCad as well.

use ecad_model::Schematic;
use ecad_nets::{Item, Nets, Owner, Page, net_changes, whole_wire};

#[path = "../../../kicad/tests/common/mod.rs"]
mod common;
#[path = "../pads/mod.rs"]
mod pads;

mod by_name;
mod files;
use files::*;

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
fn a_whole_wire_goes_round_corners_and_ends_at_dots_and_pins() {
    let r = |at| symbol("R", at, "1k", &[("/top", "R1")]);
    let (s, _) = load(
        &[
            // From a pin, round two corners with a label on one, to a dot.
            r((50.0, 50.0)),
            wire("wire", (52.54, 50.0), (60.0, 50.0)),
            wire("wire", (60.0, 60.0), (60.0, 50.0)),
            wire("wire", (60.0, 60.0), (70.0, 60.0)),
            label("label", "A", (60.0, 50.0)),
            // The two that go on from the dot.
            wire("wire", (70.0, 60.0), (80.0, 60.0)),
            wire("wire", (70.0, 60.0), (70.0, 70.0)),
            "(junction (at 70 60) (diameter 0) (color 0 0 0 0) (uuid \"j\"))".to_owned(),
            // One goes on from the other side of the pin, and one meets a bus.
            wire("wire", (52.54, 50.0), (52.54, 40.0)),
            wire("bus", (52.54, 40.0), (52.54, 30.0)),
            // A ring, and one that only crosses it.
            wire("wire", (90.0, 90.0), (99.0, 90.0)),
            wire("wire", (99.0, 90.0), (99.0, 99.0)),
            wire("wire", (99.0, 99.0), (90.0, 90.0)),
            wire("wire", (95.0, 80.0), (95.0, 99.0)),
        ]
        .concat(),
        "",
    );
    let page = Page::new(&s, 0).unwrap();
    for whole in [&[0, 1, 2][..], &[3], &[4], &[5], &[6], &[7, 8, 9], &[10]] {
        for &piece in whole {
            assert_eq!(whole_wire(page, piece), whole);
        }
    }
    assert!(whole_wire(page, 11).is_empty());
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

#[test]
fn nets_that_changed_are_found_by_their_pins() {
    let r = |n: &str, x| symbol("R", (x, 50.0), "1k", &[("/top", n)]);
    let parts = r("R1", 50.0) + &r("R2", 70.0) + &r("R3", 90.0);
    let joined = wire("wire", (52.54, 50.0), (67.46, 50.0));
    let name = |x| label("label", "A", (x, 50.0));
    let changes = |before: &str, after: &str| -> Vec<(Vec<String>, Vec<String>)> {
        let (a, b) = (load(before, ""), load(after, ""));
        let named = |nets: &Nets, of: &[ecad_nets::Net]| of.iter().map(|&n| nets.name(n).to_owned()).collect();
        let all = net_changes((&a.0, &a.1), (&b.0, &b.1));
        all.iter()
            .map(|c| (named(&a.1, &c.before), named(&b.1, &c.after)))
            .collect()
    };
    let (apart, whole) = (["unconnected-(R1-Pad2)", "unconnected-(R2-Pad1)"], ["Net-(R1-Pad2)"]);
    let list = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(changes(&parts, &parts), []);
    assert_eq!(
        changes(&parts, &(parts.clone() + &joined)),
        [(list(&apart), list(&whole))]
    );
    assert_eq!(
        changes(&(parts.clone() + &joined), &parts),
        [(list(&whole), list(&apart))]
    );
    let named = parts.clone() + &joined + &name(60.0);
    assert_eq!(
        changes(&(parts.clone() + &joined), &named),
        [(list(&whole), list(&["/A"]))]
    );
    // One name on a net and on a pin that joins it, and a part that goes.
    let more = named.clone() + &name(87.46);
    assert_eq!(
        changes(&named, &more),
        [(list(&["/A", "unconnected-(R3-Pad1)"]), list(&["/A"]))]
    );
    let less = r("R1", 50.0) + &r("R2", 70.0) + &joined + &name(60.0) + &name(87.46);
    assert_eq!(
        changes(&more, &less),
        [
            (list(&["/A"]), list(&["/A"])),
            (list(&["unconnected-(R3-Pad2)"]), vec![])
        ]
    );
}
