//! A symbol written back into its library: byte for byte when nothing changed, and with every edit of the symbol
//! editor when something did, so that KiCad reads the same symbol. The other symbols of the library stay as they are.
//!
//! The slow tests need KiCad. Run them with `cargo test --release -- --ignored`.

mod common;

use std::path::Path;

use common::*;
use ecad_kicad::{Tree, new_symbol_library, parse_symbols, write_library_symbol};
use ecad_model::*;

/// A library of our own in KiCad 10's words: an op-amp, and a symbol that extends it.
const LIBRARY: &str = r#"(kicad_symbol_lib
	(version 20251024)
	(generator "kicad_symbol_editor")
	(generator_version "10.0")
	(symbol "OPAMP"
		(pin_names
			(offset 0.127)
		)
		(exclude_from_sim no)
		(in_bom yes)
		(on_board yes)
		(in_pos_files yes)
		(duplicate_pin_numbers_are_jumpers no)
		(property "Reference" "U"
			(at 0 5.08 0)
			(show_name no)
			(do_not_autoplace no)
			(effects
				(font
					(size 1.27 1.27)
				)
				(justify left)
			)
		)
		(property "Value" "OPAMP"
			(at 0 -5.08 0)
			(show_name no)
			(do_not_autoplace no)
			(effects
				(font
					(size 1.27 1.27)
				)
				(justify left)
			)
		)
		(property "Footprint" ""
			(at 0 0 0)
			(show_name no)
			(do_not_autoplace no)
			(hide yes)
			(effects
				(font
					(size 1.27 1.27)
				)
			)
		)
		(property "Datasheet" ""
			(at 0 0 0)
			(show_name no)
			(do_not_autoplace no)
			(hide yes)
			(effects
				(font
					(size 1.27 1.27)
				)
			)
		)
		(property "Description" "Operational amplifier"
			(at 0 0 0)
			(show_name no)
			(do_not_autoplace no)
			(hide yes)
			(effects
				(font
					(size 1.27 1.27)
				)
			)
		)
		(symbol "OPAMP_1_1"
			(polyline
				(pts
					(xy -5.08 5.08) (xy 5.08 0) (xy -5.08 -5.08) (xy -5.08 5.08)
				)
				(stroke
					(width 0.254)
					(type default)
				)
				(fill
					(type background)
				)
			)
			(pin input line
				(at -7.62 2.54 0)
				(length 2.54)
				(name "+"
					(effects
						(font
							(size 1.27 1.27)
						)
					)
				)
				(number "3"
					(effects
						(font
							(size 1.27 1.27)
						)
					)
				)
			)
			(pin input line
				(at -7.62 -2.54 0)
				(length 2.54)
				(name "-"
					(effects
						(font
							(size 1.27 1.27)
						)
					)
				)
				(number "2"
					(effects
						(font
							(size 1.27 1.27)
						)
					)
				)
			)
			(pin output line
				(at 7.62 0 180)
				(length 2.54)
				(name ""
					(effects
						(font
							(size 1.27 1.27)
						)
					)
				)
				(number "1"
					(effects
						(font
							(size 1.27 1.27)
						)
					)
				)
			)
		)
		(embedded_fonts no)
	)
	(symbol "TL071"
		(extends "OPAMP")
		(property "Reference" "U"
			(at 0 5.08 0)
			(show_name no)
			(do_not_autoplace no)
			(effects
				(font
					(size 1.27 1.27)
				)
				(justify left)
			)
		)
		(property "Value" "TL071"
			(at 0 -5.08 0)
			(show_name no)
			(do_not_autoplace no)
			(effects
				(font
					(size 1.27 1.27)
				)
				(justify left)
			)
		)
		(embedded_fonts no)
	)
)
"#;

fn read(text: &str) -> Vec<SymbolDef> {
    parse_symbols(text.as_bytes().to_vec(), Path::new("Mine.kicad_sym"))
        .unwrap()
        .symbols
}

fn named(text: &str, name: &str) -> SymbolDef {
    read(text)
        .into_iter()
        .find(|s| s.id.ends_with(&format!(":{name}")))
        .unwrap()
}

/// The symbol without what says where in its file each thing was.
fn plain(mut s: SymbolDef) -> SymbolDef {
    s.properties.iter_mut().for_each(|p| p.text.src = None);
    for unit in &mut s.units {
        unit.shapes.iter_mut().for_each(|shape| shape.src = None);
        unit.texts.iter_mut().for_each(|text| text.src = None);
    }
    s
}

/// Writes the edit, reads it back and checks that the symbol is as edited and the rest of the file as it was.
fn round_trip(name: &str, edit: impl FnOnce(&mut SymbolDef)) -> String {
    let mut edited = named(LIBRARY, name);
    edit(&mut edited);
    let written = write_library_symbol(LIBRARY, Some(name), &edited, None).unwrap();
    let new_name = edited.id.split_once(':').unwrap().1.to_owned();
    assert_eq!(plain(named(&written, &new_name)), plain(edited), "{written}");
    written
}

#[test]
fn an_unchanged_symbol_is_written_byte_for_byte() {
    for name in ["OPAMP", "TL071"] {
        let same = write_library_symbol(LIBRARY, Some(name), &named(LIBRARY, name), None).unwrap();
        assert_eq!(same, LIBRARY);
    }
}

#[test]
fn a_moved_pin_changes_only_its_own_place() {
    let written = round_trip("OPAMP", |s| s.units[0].pins[0].at = Point::mm(-10.16, -2.54));
    let changed: Vec<(&str, &str)> = LIBRARY.lines().zip(written.lines()).filter(|(a, b)| a != b).collect();
    assert_eq!(changed, [("\t\t\t\t(at -7.62 2.54 0)", "\t\t\t\t(at -10.16 2.54 0)")]);
    assert_eq!(LIBRARY.lines().count(), written.lines().count());
}

#[test]
fn every_edit_of_the_editor_is_read_back() {
    round_trip("OPAMP", |s| {
        let pin = &mut s.units[0].pins[2];
        (pin.name, pin.kind, pin.shape, pin.visible) = ("OUT".into(), PinKind::TriState, PinShape::Inverted, false);
        pin.length = 3_810_000;
        pin.angle = 90.0;
    });
    round_trip("OPAMP", |s| {
        s.units[0].shapes[0].fill = SchFill::None;
        s.units[0].shapes[0].width = 0;
        let arc = SchShape {
            kind: ShapeKind::Arc(Arc3 {
                start: Point::mm(0., 1.27),
                mid: Point::mm(1.27, 0.),
                end: Point::mm(0., -1.27),
            }),
            src: None,
            ..s.units[0].shapes[0].clone()
        };
        s.units[0].shapes.push(arc);
        s.units[0].texts.push(SchText {
            text: "Amp".into(),
            at: Point::mm(1.27, 2.54),
            angle: 90.0,
            ..s.properties[0].text.clone()
        });
    });
    round_trip("OPAMP", |s| {
        s.properties[1].text.text = "TL072".into();
        s.properties[0].text.visible = false;
        s.properties[2].text.at = Point::mm(2.54, 2.54);
        let mut mpn = s.properties[2].clone();
        (mpn.name, mpn.text.text, mpn.text.src) = ("MPN".into(), "TL072CP".into(), None);
        s.properties.push(mpn);
    });
    round_trip("OPAMP", |s| {
        (s.power, s.show_pin_numbers, s.show_pin_names, s.in_bom) = (true, false, false, false);
        s.pin_name_offset = 508_000;
    });
}

#[test]
fn units_and_body_styles_come_and_go() {
    round_trip("OPAMP", |s| {
        let mut b = s.units[0].clone();
        b.unit = 2;
        b.shapes.iter_mut().for_each(|shape| shape.src = None);
        for (pin, number) in b.pins.iter_mut().zip(["5", "6", "7"]) {
            pin.number = number.into();
        }
        let mut alternate = s.units[0].clone();
        alternate.body = 2;
        s.units.extend([b, alternate]);
        s.functions.push(PinFunction {
            pin: "7".into(),
            name: "SPARE".into(),
            kind: PinKind::Passive,
            shape: PinShape::Line,
        });
    });
    let written = round_trip("OPAMP", |s| {
        s.units[0].pins.remove(1);
        s.id = "Mine:OPAMP_RENAMED".into();
    });
    assert!(written.contains("(symbol \"OPAMP_RENAMED_1_1\""));
    assert!(
        written.contains("(extends \"OPAMP\")"),
        "the other symbols stay as they were"
    );
}

#[test]
fn a_derived_symbol_writes_only_its_fields() {
    let written = round_trip("TL071", |s| {
        s.properties[1].text.text = "TL071CP".into();
        s.properties[2].text.text = "Package_DIP:DIP-8_W7.62mm".into();
    });
    let derived = &written[written.find("(symbol \"TL071\"").unwrap()..];
    assert!(derived.contains("TL071CP") && derived.contains("Package_DIP"));
    assert!(!derived.contains("(pin "));
}

#[test]
fn a_new_symbol_goes_in_by_its_name_and_a_taken_name_is_refused() {
    let mut new = named(LIBRARY, "OPAMP");
    new.id = "Mine:LM358".into();
    let written = write_library_symbol(LIBRARY, None, &plain(new.clone()), None).unwrap();
    assert!(written.find("\"LM358\"").unwrap() < written.find("\"OPAMP\"").unwrap());
    assert_eq!(plain(named(&written, "LM358")), plain(new.clone()));
    assert_eq!(read(&written).len(), 3);
    new.id = "Mine:TL071".into();
    assert!(write_library_symbol(LIBRARY, None, &new, None).is_err());
    let derived = write_library_symbol(LIBRARY, None, &plain(named(LIBRARY, "TL071")), Some("OPAMP"));
    assert!(derived.is_err(), "TL071 is taken");
    let empty = new_symbol_library();
    let first = write_library_symbol(&empty, None, &plain(new), None).unwrap();
    assert_eq!(read(&first).len(), 1);
}

/// Every symbol KiCad comes with, taken out of its library and written in again as a new one, is written as KiCad
/// wrote it, but for what the model does not hold: a line said to be solid rather than of the usual style, fields
/// marked private or with their names shown, symbols left out of simulation, the names of units, texts between
/// drawings, and texts at angles other than quarter turns. On KiCad 10.0.0 that leaves 127 of 10,509, which only
/// matters for a part of a symbol that is changed, as what is not changed keeps its text.
#[test]
#[ignore]
fn symbols_written_anew_are_as_kicad_writes_them() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let libraries = files(&[installed().join("symbols")], |name| name.ends_with(".kicad_sym"));
    let (counted, same) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each(&libraries, |path| {
        let text = std::fs::read_to_string(path).unwrap();
        let tree = Tree::parse(text.clone().into_bytes()).unwrap();
        for (symbol, node) in read(&text).into_iter().zip(tree.root().all("symbol")) {
            let name = symbol.id.split_once(':').unwrap().1.to_owned();
            // One that extends another holds what it takes over, which only the round trip above can check.
            if node.get("extends").is_some() {
                continue;
            }
            let mut without = tree.clone();
            without.remove(node.id()).unwrap();
            let without = String::from_utf8(without.to_bytes().into_owned()).unwrap();
            let written = write_library_symbol(&without, None, &symbol, None).unwrap();
            counted.fetch_add(1, Relaxed);
            if written == text {
                same.fetch_add(1, Relaxed);
            } else if std::env::var_os("SHOW").is_some() {
                let diff = text.lines().zip(written.lines()).find(|(a, b)| a != b);
                eprintln!("{} {name}: {diff:?}", shown(path));
            }
        }
    });
    let (counted, same) = (counted.into_inner(), same.into_inner());
    eprintln!("{same} of {counted} symbols written anew are as KiCad wrote them");
    assert!(counted > 10_000);
    assert!(same * 1000 >= counted * 987, "{same} of {counted}");
}

/// KiCad reads what was written, and its own copy of it is the same symbol.
#[test]
#[ignore]
fn kicad_reads_every_edit() {
    let folder = Folder::new("symbols");
    let written = round_trip("OPAMP", |s| {
        s.units[0].pins[0].kind = PinKind::PowerIn;
        let mut b = s.units[0].clone();
        b.unit = 2;
        s.units.push(b);
        s.properties[1].text.text = "Changed".into();
    });
    let (ours, theirs) = (folder.0.join("ours.kicad_sym"), folder.0.join("theirs.kicad_sym"));
    std::fs::write(&ours, &written).unwrap();
    let saved = kicad(&["sym", "upgrade", "--force", &shown(&ours), "-o", &shown(&theirs)]);
    assert!(saved, "KiCad could not read what was written");
    let again = std::fs::read_to_string(&theirs).unwrap();
    // KiCad puts pins in order of their numbers.
    let sorted = |mut s: SymbolDef| {
        s.units
            .iter_mut()
            .for_each(|u| u.pins.sort_by(|a, b| a.number.cmp(&b.number)));
        plain(s)
    };
    for name in ["OPAMP", "TL071"] {
        assert_eq!(sorted(named(&again, name)), sorted(named(&written, name)));
    }
}
