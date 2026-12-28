//! Small hand-written files, whose readings KiCad's own exports were seen to agree with.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::Folder;
use ecad_kicad::{NoteKind, load_board, load_schematic, load_schematic_copy, load_symbols, write_schematic};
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
fn copper_that_differs_from_layer_to_layer_is_read() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../edit/tests/files/rare.kicad_pcb");
    let b = load_board(&path).unwrap().board;
    let layers = ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"].map(|name| b.layer(name).unwrap());
    let sizes = |n: usize| layers.map(|l| b.vias[n].size_on(l));
    assert_eq!(sizes(2), [600_000, 500_000, 500_000, 900_000]);
    assert_eq!(sizes(3), [600_000, 600_000, 700_000, 800_000]);

    let pads = &b.footprints[2].pads;
    let pad = |n: usize, layer: usize| pads[n].on(layers[layer]);
    assert_eq!(
        (pad(0, 0).size, pad(0, 0).offset),
        ((1_600_000, 2_000_000), mm(0.1, 0.2))
    );
    assert_eq!(
        (&pad(0, 1).shape, pad(0, 2).size),
        (&PadShape::Circle, (1_200_000, 1_200_000))
    );
    let back = pad(0, 3);
    assert!(matches!(&back.shape, PadShape::Custom { rect: true, parts } if parts.len() == 1));
    assert_eq!((back.size, back.offset), ((1_000_000, 1_000_000), mm(0.3, 0.0)));
    assert!(b.vias[3].free && !b.vias[2].free);
    assert_eq!(&*pads[0].pin_type, "power_in");
    // The mask over the back is like the copper there.
    assert_eq!(pads[0].on(b.layer("B.Mask").unwrap()).size, back.size);
    assert_eq!(
        [0, 1, 2, 3].map(|l| pad(1, l).shape.clone()),
        [PadShape::Circle, PadShape::Rect, PadShape::Circle, PadShape::Oval,]
    );
}

#[test]
fn how_vias_are_closed_is_read() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../edit/tests/files/rare.kicad_pcb");
    let b = load_board(&path).unwrap().board;
    let bare = |n: usize| [Side::Top, Side::Bottom].map(|side| b.is_bare(&b.vias[n], side));
    // The board leaves the bottom open. The second via opens the top itself, and does not reach the bottom.
    assert_eq!([bare(0), bare(1)], [[false, true], [true, false]]);
    let cover = b.vias[1].cover.or(b.cover);
    assert_eq!((cover.filled, cover.capped), (Some(true), Some(true)));
    assert_eq!(cover.plugged, [Some(false), Some(true)]);
    assert_eq!(b.vias[0].cover.or(b.cover).filled, Some(false));
    assert_eq!(b.drill_origin, Some(mm(100.0, 120.0)));
}

#[test]
fn what_is_drilled_out_again_is_read() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../edit/tests/files/rare.kicad_pcb");
    let b = load_board(&path).unwrap().board;
    let widths = |machining| [0, 1, 2, 3].map(|n| b.milled(machining, LayerId(n)).map(|width| width / 10_000));
    // Without a stack-up the inner layers are a third of the board apart, where the cone is a point already.
    let via = &b.vias[4].machining;
    assert_eq!(widths(via.as_deref()), [Some(100), None, Some(50), Some(50)]);
    let pad = &b.footprints[2].pads[1].machining;
    assert_eq!(widths(pad.as_deref()), [Some(110), None, None, Some(250)]);
    assert!(b.vias[3].machining.is_none());
}

#[test]
fn what_parts_join_and_pads_are_for_is_read() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../edit/tests/files/rare.kicad_pcb");
    let b = load_board(&path).unwrap().board;
    let part = &b.footprints[2];
    let groups: Vec<_> = part.joined_pads.iter().map(|group| group.join(" ")).collect();
    assert_eq!(
        (part.same_numbers_join, groups.join(", ").as_str()),
        (true, "1 2, 3 4 5")
    );
    let used: Vec<_> = part.pads.iter().map(|pad| pad.used_as).collect();
    assert_eq!(used, [PadUse::Castellated, PadUse::Plain]);
}

#[test]
fn what_only_the_library_shows_is_not_on_the_board() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../edit/tests/files/rare.kicad_pcb");
    let b = load_board(&path).unwrap().board;
    let part = &b.footprints[2];
    assert_eq!(part.private.layers, on(&b, &["Dwgs.User", "F.Fab"]));
    assert_eq!((part.private.shapes.len(), part.private.texts.len()), (1, 1));
    assert_eq!((part.shapes.len(), part.texts.len()), (1, 0));
    let shown = |n: usize| part.properties[n].text.as_ref().unwrap().visible;
    assert!(shown(0) && !shown(1));
}

#[test]
fn what_has_no_place_in_the_model_is_drawn() {
    let b = load_board(&file("new.kicad_pcb")).unwrap().board;
    let words: Vec<_> = b.texts.iter().map(|t| (&*t.text, t.at)).collect();
    // The text of a box starts at its margins, from the outside of the line round it.
    assert_eq!(words, [("Boxed", mm(10.95, 30.95)), ("20.00 mm", mm(20.0, 43.85))]);
    let has = |start, end| {
        let line = ShapeKind::Line { start, end };
        b.shapes.iter().any(|s| s.kind == line)
    };
    assert!(has(mm(10.0, 40.5), mm(10.0, 45.5)));
    assert!(has(mm(10.0, 45.0), mm(30.0, 45.0)));
}

#[test]
fn lines_break_and_stop_at_texts() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../edit/tests/files/rare.kicad_pcb");
    let b = load_board(&path).unwrap().board;
    let boxed = b.texts.iter().find(|t| t.room.is_some()).unwrap();
    // Upright, its lines have the longer side of the box, less its margins and the pen, and with the line round it.
    assert_eq!(boxed.room, Some(mm(13.35, 0.0).x));
    // The board has no title.
    assert_eq!(ecad_text::says(boxed, None, &b).text, "Rev B of , not to\nbe sold");
    let leader = b.texts.iter().find(|t| &*t.text == "Plugged").unwrap();
    let frame = b.shapes.iter().find_map(|s| match &s.kind {
        ShapeKind::Polygon(rings) if s.src == leader.src => Some(Rect::around(rings.concat())),
        _ => None,
    });
    let reaches = ShapeKind::Line {
        start: mm(125.0, 114.0),
        end: Point::new(frame.unwrap().min.x, mm(0.0, 114.0).y),
    };
    assert!(b.shapes.iter().any(|s| s.kind == reaches));
}

/// As KiCad plots the dimensions of its test board `issue5990`.
#[test]
fn a_point_on_the_crossbar_gets_no_line_to_it() {
    let folder = Folder::new("dimension");
    let path = folder.0.join("a.kicad_pcb");
    let text = "(kicad_pcb (version 20260206) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (17 \"Dwgs.User\" user))
        (dimension (type orthogonal) (layer \"Dwgs.User\") (pts (xy 0 0) (xy 60 23)) (height 60) (orientation 1)
        (style (thickness 0.1) (arrow_length 1) (extension_height 0.6) (extension_offset 0.5))))";
    std::fs::write(&path, text).unwrap();
    let board = load_board(&path).unwrap().board;
    let level: Vec<_> = board
        .shapes
        .iter()
        .filter_map(|s| match s.kind {
            ShapeKind::Line { start, end } if start.y == end.y && start != end => Some((start, end)),
            _ => None,
        })
        .collect();
    assert_eq!(level, [(mm(0.5, 0.0), mm(60.6, 0.0))]);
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

/// KiCad keeps a colour of the edge in its stroke, and has one for the inside in every file, which often isn't seen.
#[test]
fn the_colours_of_a_sheet_are_written_and_taken_back() {
    let folder = Folder::new("colours");
    for name in ["top.kicad_sch", "below.kicad_sch"] {
        std::fs::copy(file(name), folder.0.join(name)).unwrap();
    }
    let top = folder.0.join("top.kicad_sch");
    let colours = |path: &std::path::Path| {
        let child = load_schematic(path).unwrap().schematic.sheets[0].children[0].clone();
        (child.border, child.fill)
    };
    assert_eq!(colours(&top), (None, None));
    let (edge, inside) = (Some([192, 57, 43, 255]), Some([251, 218, 213, 255]));
    for now in [(edge, inside), (None, inside), (None, None)] {
        let loaded = load_schematic(&top).unwrap();
        let mut edited = loaded.schematic.clone();
        let sheet = Arc::make_mut(&mut Arc::make_mut(&mut edited.sheets)[0]);
        let child = &mut Arc::make_mut(&mut sheet.children)[0];
        (child.border, child.fill) = now;
        for written in write_schematic(&loaded, &edited).unwrap() {
            std::fs::write(&written.path, written.tree.to_bytes()).unwrap();
        }
        assert_eq!(colours(&top), now);
    }
}
