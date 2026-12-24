//! Small hand-written files, whose readings KiCad's own exports were seen to agree with.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::Folder;
use ecad_kicad::{NoteKind, load_board, load_schematic, load_schematic_copy, load_symbols};
use ecad_model::*;

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files").join(name)
}

fn mm(x: f64, y: f64) -> Point {
    let nm = |v: f64| (v * 1e6).round() as Nm;
    Point::new(nm(x), nm(y))
}

fn on(board: &Board, names: &[&str]) -> LayerSet {
    let mut set = LayerSet::default();
    names.iter().for_each(|n| set.insert(board.layer(n).unwrap()));
    set
}

#[test]
fn a_new_board_is_read() {
    let loaded = load_board(&file("new.kicad_pcb")).unwrap();
    let b = &loaded.board;
    let (a, power) = (b.net("A").unwrap(), b.net("B").unwrap());
    assert_eq!(b.thickness, 1_200_000);
    assert_eq!(
        (&*b.title.title, &*b.title.revision, &*b.title.paper),
        ("Small board", "B", "A5")
    );
    assert_eq!(&*b.title.comments[1], "second");
    let copper: Vec<&str> = b.copper().map(|l| &*b.layers[l.0 as usize].name).collect();
    assert_eq!(copper, ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"]);
    assert_eq!(b.layers[0].title.as_deref(), Some("Top"));

    // From the project beside it. Its pattern `B*` puts net B in the second class.
    assert_eq!(b.limits.clearance, Some(110_000));
    assert_eq!(b.limits.track_width, Some(120_000));
    assert_eq!(b.limits.edge_clearance, Some(300_000));
    assert_eq!(b.limits.mask_margin, 50_000);
    assert_eq!(&*b.classes[b.nets[power.0 as usize].class as usize].name, "Power");
    assert_eq!(b.nets[a.0 as usize].class, 0);
    assert_eq!(b.classes[0].via_drill, Some(300_000));
    assert_eq!(b.classes[1].clearance, None);

    let arc = Arc3 {
        start: mm(25.0, 21.0),
        mid: mm(26.414214, 21.585786),
        end: mm(27.0, 23.0),
    };
    assert_eq!(b.tracks[1].shape, TrackShape::Arc(arc));
    assert_eq!((b.tracks[1].net, b.tracks[1].width), (a, 250_000));

    // The first via has rings at its ends and where the track on In2 joins it. The second keeps all of its own.
    assert_eq!(b.vias[0].pads, on(b, &["F.Cu", "In2.Cu", "B.Cu"]));
    assert_eq!(b.vias[1].pads, on(b, &["In2.Cu", "B.Cu"]));
    assert_eq!(b.vias[1].kind, ViaKind::Blind);
    assert_eq!(b.vias[1].span, (b.layer("In2.Cu").unwrap(), b.layer("B.Cu").unwrap()));

    let zone = &b.zones[0];
    assert_eq!((zone.net, zone.layers), (power, on(b, &["F.Cu", "B.Cu"])));
    assert_eq!((zone.clearance, zone.min_width, zone.priority), (400_000, 200_000, 3));
    assert_eq!((zone.join, zone.spoke_width), (PadJoin::SpokesOnHoles, 600_000));
    assert_eq!(zone.fills[0].outline[2], mm(59.9, 29.9));

    let notes: Vec<_> = loaded.notes.iter().map(|n| (n.kind, &*n.what)).collect();
    assert_eq!(notes[0], (NoteKind::LeftOut, "image"));
    assert!(notes[1..].iter().all(|n| n.0 == NoteKind::Approximate), "{notes:?}");
}

#[test]
fn footprints_are_put_where_kicad_puts_them() {
    let b = load_board(&file("new.kicad_pcb")).unwrap().board;
    let (top, bottom) = (&b.footprints[0], &b.footprints[1]);
    assert_eq!((top.reference(), top.value(), top.side), ("R1", "10k", Side::Top));
    // A quarter turn against the clock sends what was on the right up.
    assert_eq!(top.place.apply(top.pads[0].at), mm(20.0, 21.0));
    assert_eq!(top.place.apply(top.pads[1].at), mm(20.0, 19.0));
    assert_eq!((top.pads[0].angle, top.pads[1].angle), (90.0, 135.0));
    assert_eq!(top.pads[0].shape, PadShape::RoundRect { ratio: 0.25 });
    let PadShape::Custom { rect: false, parts } = &top.pads[1].shape else {
        panic!("{:?}", top.pads[1].shape);
    };
    let outline = vec![vec![mm(0.0, 0.0), mm(1.0, 0.0), mm(1.0, 0.4)]];
    assert_eq!(parts[0].kind, ShapeKind::Polygon(outline));

    assert_eq!((bottom.reference(), bottom.side), ("J1", Side::Bottom));
    let pad = &bottom.pads[0];
    assert_eq!(bottom.place.apply(pad.at), mm(41.732051, 19.0));
    assert_eq!(
        (pad.kind, pad.angle, pad.offset),
        (PadKind::Through, 210.0, mm(0.1, 0.0))
    );
    assert_eq!(pad.drill, Some((1_000_000, 600_000)));
    // Nothing joins it inside, so it only has copper at both ends.
    assert_eq!(pad.layers, on(&b, &["F.Cu", "B.Cu", "F.Mask", "B.Mask"]));
    let name = bottom.properties[0].text.as_ref().unwrap();
    assert!(name.style.mirrored && name.style.h == HAlign::Left);
    // The file has 210, which would be upside down.
    assert_eq!(bottom.properties[1].text.as_ref().unwrap().angle, 30.0);
}

#[test]
fn what_has_no_place_in_the_model_is_drawn() {
    let b = load_board(&file("new.kicad_pcb")).unwrap().board;
    let words: Vec<_> = b.texts.iter().map(|t| (&*t.text, t.at)).collect();
    // The text of a box starts at its margins.
    assert_eq!(words, [("Boxed", mm(11.0, 31.0)), ("20.00 mm", mm(20.0, 43.85))]);
    let has = |start, end| {
        let line = ShapeKind::Line { start, end };
        b.shapes.iter().any(|s| s.kind == line)
    };
    assert!(has(mm(10.0, 40.5), mm(10.0, 45.5)));
    assert!(has(mm(10.0, 45.0), mm(30.0, 45.0)));
}

#[test]
fn an_old_board_is_read() {
    let loaded = load_board(&file("old.kicad_pcb")).unwrap();
    let b = &loaded.board;
    assert_eq!(b.copper().count(), 2);
    assert_eq!(b.layers[b.tracks[0].layer.0 as usize].name.as_ref(), "B.Cu");
    assert_eq!(b.net("GND"), Some(b.tracks[0].net));
    // Net 9 is not in the list.
    assert_eq!(b.tracks[1].net, NetId::NONE);
    assert_eq!((loaded.notes[0].kind, loaded.notes[0].line), (NoteKind::Problem, 46));
    let f = &b.footprints[0];
    assert_eq!((f.reference(), f.value()), ("J1", "Old"));
    // The hole takes all the copper of the second pad.
    assert!(
        b.copper()
            .all(|l| f.pads[0].layers.contains(l) && !f.pads[1].layers.contains(l))
    );
    assert!(matches!(b.shapes[0].kind, ShapeKind::Arc(a) if a.mid == mm(32.12132, 10.87868)));
}

#[test]
fn a_sheet_used_twice_has_its_own_references() {
    let loaded = load_schematic(&file("top.kicad_sch")).unwrap();
    assert_eq!(loaded.notes, []);
    let s = &loaded.schematic;
    let used: Vec<_> = s
        .instances
        .iter()
        .map(|i| (i.sheet, &*i.name, &*i.page, i.parent))
        .collect();
    assert_eq!(
        used,
        [
            (0, "top", "1", None),
            (1, "First", "2", Some(0)),
            (1, "Second", "3a", Some(0))
        ]
    );
    let r = &s.sheets[1].symbols[0];
    let named = |i: &SheetInstance| r.instances.iter().find(|u| u.path == i.path).unwrap().reference.clone();
    assert_eq!(
        [&s.instances[1], &s.instances[2]].map(named),
        ["R1", "R2"].map(Arc::from)
    );
    let alias = &s.sheets[0].bus_aliases[0];
    assert_eq!(
        (&*alias.name, &alias.members[..]),
        ("PAIR", &["P", "N"].map(Arc::from)[..])
    );
    assert_eq!(s.sheets[0].children[0].pins[0].at, mm(30.48, 45.72));
    assert_eq!(s.sheets[1].labels[0].kind, LabelKind::Hierarchical(PortShape::Input));
}

#[test]
fn a_sheet_that_holds_itself_ends() {
    let folder = Folder::new("loop");
    let text = std::fs::read_to_string(file("top.kicad_sch")).unwrap();
    let path = folder.0.join("top.kicad_sch");
    std::fs::write(&path, text.replace("below.kicad_sch", "top.kicad_sch")).unwrap();
    let loaded = load_schematic(&path).unwrap();
    assert_eq!(
        (loaded.schematic.sheets.len(), loaded.schematic.instances.len()),
        (1, 1)
    );
    assert_eq!(loaded.notes[0].kind, NoteKind::Problem);
}

/// As when changes are restored that were not saved: one of a file that is there, and one of a sheet that is not.
#[test]
fn sheets_can_be_read_from_copies() {
    let folder = Folder::new("copies");
    let (top, kept) = (folder.0.join("top.kicad_sch"), folder.0.join("kept"));
    std::fs::create_dir(&kept).unwrap();
    std::fs::copy(file("top.kicad_sch"), &top).unwrap();
    std::fs::copy(file("below.kicad_sch"), kept.join("1")).unwrap();
    let text = std::fs::read_to_string(&top)
        .unwrap()
        .replace("Small design", "Other design");
    std::fs::write(kept.join("2"), text).unwrap();
    let copies = [
        (folder.0.join("below.kicad_sch"), kept.join("1")),
        (top.clone(), kept.join("2")),
    ];
    let loaded = load_schematic_copy(&top, &copies).unwrap();
    assert_eq!(loaded.schematic.sheets.len(), 2);
    assert_eq!(&*loaded.schematic.sheets[0].title.title, "Other design");
    assert_eq!((&loaded.files[0].path, &loaded.files[1].path), (&top, &copies[0].0));
}

#[test]
fn a_symbol_is_turned_before_it_is_mirrored() {
    let s = load_schematic(&file("top.kicad_sch")).unwrap().schematic;
    let sheet = &s.sheets[0];
    let amp = &sheet.symbols[0];
    let def = &sheet.library[amp.def.unwrap()];
    let unit = def.units.iter().find(|u| u.unit == amp.unit).unwrap();
    let out = unit.pins.iter().find(|p| &*p.number == "1").unwrap();
    assert_eq!((amp.place.angle, amp.mirror), (90.0, Mirror::X));
    assert_eq!(amp.apply(out.at), sheet.wires[0].start);
    // Drawn upside down in the library's own view, whose y points up.
    assert_eq!(unit.pins[0].at, mm(-7.62, -2.54));
}

#[test]
fn an_old_sheet_takes_what_the_top_sheet_says_of_its_symbols() {
    let s = load_schematic(&file("old.kicad_sch")).unwrap().schematic;
    let sheet = &s.sheets[0];
    assert_eq!(&*s.instances[0].page, "7");
    let coil = &sheet.symbols[0];
    assert_eq!(&*coil.instances[0].reference, "L4");
    let says = |s: &Symbol, name: &str| {
        let p = s.properties.iter().find(|p| &*p.name == name);
        p.unwrap().text.text.to_string()
    };
    assert_eq!(
        (says(coil, "Value"), says(coil, "Footprint")),
        ("10uH".into(), "Small:L".into())
    );
    // The net of an old power symbol is the name of its hidden pin.
    assert_eq!(says(&sheet.symbols[1], "Value"), "VCC");
    let ShapeKind::Arc(arc) = sheet.library[0].units[0].shapes[0].kind else {
        panic!();
    };
    assert_eq!((arc.start, arc.mid), (mm(0.0, 2.54), mm(0.635, 1.905)));
}

#[test]
fn a_symbol_that_extends_another_has_its_drawing() {
    let symbols = load_symbols(&file("small.kicad_sym")).unwrap().symbols;
    let [amp, amp2] = &symbols[..] else { panic!() };
    assert_eq!((&*amp.id, &*amp2.id), ("small:Amp", "small:Amp2"));
    assert_eq!(amp.units, amp2.units);
    let says = |s: &SymbolDef, name: &str| {
        let p = s.properties.iter().find(|p| &*p.name == name);
        p.unwrap().text.text.to_string()
    };
    assert_eq!(
        (says(amp2, "Value"), says(amp2, "Datasheet")),
        ("Amp2".into(), "amp2.pdf".into())
    );
}
