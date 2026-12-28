//! A footprint's own file: written back byte for byte when nothing changed, and with every edit of the footprint
//! editor when something did, so that KiCad reads the same footprint.
//!
//! The slow tests need KiCad. Run them with `cargo test --release -- --ignored`.

mod common;

use std::sync::Arc;

use common::*;
use ecad_kicad::{new_footprint, parse_footprint, write_footprint};
use ecad_model::*;

const SOIC: &str = r#"(footprint "Tiny"
	(version 20260206)
	(generator "pcbnew")
	(layer "F.Cu")
	(descr "A small part")
	(property "Reference" "REF**"
		(at 0 -2 0)
		(layer "F.SilkS")
		(effects
			(font
				(size 1 1)
				(thickness 0.15)
			)
		)
	)
	(property "Value" "Tiny"
		(at 0 2 0)
		(layer "F.Fab")
		(effects
			(font
				(size 1 1)
				(thickness 0.15)
			)
		)
	)
	(attr smd)
	(fp_line
		(start -1 -1)
		(end 1 -1)
		(stroke
			(width 0.12)
			(type solid)
		)
		(layer "F.SilkS")
	)
	(fp_rect
		(start -1.5 -1.5)
		(end 1.5 1.5)
		(stroke
			(width 0.05)
			(type solid)
		)
		(fill no)
		(layer "F.CrtYd")
	)
	(pad "1" smd rect
		(at -0.75 0)
		(size 0.6 0.8)
		(layers "F.Cu" "F.Mask" "F.Paste")
		(die_length 0.1)
	)
	(pad "2" smd rect
		(at 0.75 0)
		(size 0.6 0.8)
		(layers "F.Cu" "F.Mask" "F.Paste")
	)
	(embedded_fonts no)
)
"#;

#[test]
fn an_unchanged_footprint_is_written_byte_for_byte() {
    let layers = layers();
    let read = read(SOIC, &layers);
    assert_eq!(write_footprint(SOIC, &layers, &read).unwrap(), SOIC);
}

#[test]
fn every_edit_of_the_editor_is_saved_and_read_back() {
    let layers = layers();
    let mut f = read(SOIC, &layers);
    let layer = |name: &str| LayerId(layers.iter().position(|l| &*l.name == name).unwrap() as u8);
    let one = &mut f.pads[0];
    one.number = "A1".into();
    one.shape = PadShape::RoundRect { ratio: 0.25 };
    one.size = (mm(0.7), mm(0.9));
    one.at = Point::mm(-0.8, 0.1);
    let two = &mut f.pads[1];
    two.kind = PadKind::Through;
    two.shape = PadShape::Circle;
    two.drill = Some((mm(0.4), mm(0.4)));
    two.layers = [layer("F.Cu"), layer("B.Cu"), layer("F.Mask"), layer("B.Mask")]
        .into_iter()
        .collect();
    let mut three = f.pads[0].clone();
    (three.number, three.at, three.src) = ("3".into(), Point::mm(0.0, 1.0), None);
    three.shape = PadShape::Trapezoid {
        delta: Point::mm(0.1, 0.0),
    };
    f.pads.push(three);
    f.shapes.remove(0);
    f.shapes.push(Shape {
        kind: ShapeKind::Arc(Arc3 {
            start: Point::mm(-1.0, 1.0),
            mid: Point::mm(0.0, 1.4),
            end: Point::mm(1.0, 1.0),
        }),
        width: mm(0.12),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: layer("F.SilkS"),
        net: NetId::NONE,
        src: None,
    });
    let mut note = f.properties[0].text.clone().unwrap();
    (note.text, note.at, note.src, note.layer) = ("${REFERENCE}".into(), Point::ZERO, None, layer("F.Fab"));
    f.texts.push(note);
    f.properties[0].text.as_mut().unwrap().style.size = (mm(0.8), mm(0.8));
    f.description = Some("Changed".into());
    f.library = "Renamed".into();
    let written = write_footprint(SOIC, &layers, &f).unwrap();
    let back = read(&written, &layers);
    assert_eq!(plain(&back), plain(&f), "{written}");
    assert!(
        written.contains("(die_length 0.1)"),
        "what the model does not hold stays"
    );
    assert!(written.starts_with("(footprint \"Renamed\""));
    // Writing it again from what was read gives the same.
    assert_eq!(write_footprint(&written, &layers, &back).unwrap(), written);
}

#[test]
fn a_pad_keeps_its_looks_on_other_layers_when_its_size_changes() {
    let layers = layers();
    let stack = "(padstack (mode front_inner_back) (layer \"Inner\" (shape circle) (size 0.9 0.9)) \
        (layer \"B.Cu\" (shape circle) (size 1.1 1.1)))";
    let pad = format!(
        "(pad \"3\" thru_hole circle (at 0 0) (size 1.4 1.4) (drill 0.5) (layers \"*.Cu\" \"*.Mask\") {stack})"
    );
    let text = SOIC.replace("(embedded_fonts no)", &format!("{pad} (embedded_fonts no)"));
    let mut f = read(&text, &layers);
    assert_eq!(f.pads[2].others.len(), 1, "a library has no inner layers");
    f.pads[2].size = (mm(1.6), mm(1.6));
    let written = write_footprint(&text, &layers, &f).unwrap();
    assert_eq!(plain(&read(&written, &layers)), plain(&f), "{written}");
    assert!(written.contains(stack), "{written}");
}

#[test]
fn a_new_footprint_has_its_fields_and_nothing_else() {
    let layers = layers();
    let text = new_footprint("Mine");
    let f = read(&text, &layers);
    assert_eq!((f.reference(), f.value(), &*f.library), ("REF**", "Mine", "Mine"));
    assert!(f.pads.is_empty() && f.shapes.is_empty() && f.flags.smd);
    assert_eq!(write_footprint(&text, &layers, &f).unwrap(), text);
}

#[test]
#[ignore = "needs KiCad's libraries"]
fn every_installed_footprint_takes_edits_without_loss() {
    let layers = layers();
    let all = files(&[installed().join("footprints")], |name| name.ends_with(".kicad_mod"));
    assert!(all.len() > 10_000, "{} footprints", all.len());
    let failed = std::sync::Mutex::new(Vec::new());
    each(&all, |path| {
        let text = std::fs::read_to_string(path).unwrap();
        let f = read(&text, &layers);
        let same = write_footprint(&text, &layers, &f).ok();
        let edited = edited(&f, &layers);
        let changed = write_footprint(&text, &layers, &edited).map(|t| plain(&read(&t, &layers)));
        let why = match changed {
            _ if same.as_deref() != Some(&text) => Some("unchanged it differs".to_owned()),
            Err(e) => Some(e.to_string()),
            Ok(back) => difference(&back, &plain(&edited)),
        };
        if let Some(why) = why {
            failed.lock().unwrap().push(format!("{}: {why}", shown(path)));
        }
    });
    let failed = failed.into_inner().unwrap();
    failed.iter().for_each(|f| println!("{f}"));
    assert!(
        failed.is_empty(),
        "{} of {}:\n{}",
        failed.len(),
        all.len(),
        failed[..failed.len().min(20)].join("\n")
    );
}

#[test]
#[ignore = "needs KiCad"]
fn kicad_reads_the_same_footprint_from_what_is_written() {
    let layers = layers();
    let folder = Folder::new("footprints");
    let (from, to) = (folder.0.join("in.pretty"), folder.0.join("out.pretty"));
    std::fs::create_dir_all(&from).unwrap();
    let names = [
        "Package_SO.pretty/SOIC-8_3.9x4.9mm_P1.27mm",
        "Package_DFN_QFN.pretty/QFN-16-1EP_3x3mm_P0.5mm_EP1.45x1.45mm",
    ];
    let mut ours = Vec::new();
    for name in names {
        let path = installed().join("footprints").join(format!("{name}.kicad_mod"));
        let text = std::fs::read_to_string(&path).unwrap();
        let f = edited(&read(&text, &layers), &layers);
        let file = path.file_name().unwrap().to_owned();
        std::fs::write(from.join(&file), write_footprint(&text, &layers, &f).unwrap()).unwrap();
        ours.push((file, plain(&f)));
    }
    std::fs::write(from.join("New.kicad_mod"), new_footprint("New")).unwrap();
    ours.push(("New.kicad_mod".into(), plain(&read(&new_footprint("New"), &layers))));
    assert!(kicad(&["fp", "upgrade", "--force", "-o", &shown(&to), &shown(&from)]));
    for (file, ours) in ours {
        let theirs = std::fs::read_to_string(to.join(&file)).unwrap();
        let mut theirs = plain(&read(&theirs, &layers));
        // KiCad adds the fields every footprint of its own has, empty.
        theirs.properties.retain(|p| ours.property(&p.name).is_some());
        theirs.properties.sort_by(|a, b| a.name.cmp(&b.name));
        let mut ours = ours;
        ours.properties.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(difference(&theirs, &ours), None, "{file:?}");
    }
}

/// What the editor does to a footprint: pads moved, made larger and numbered anew, one taken away, and a line drawn.
fn edited(f: &Footprint, layers: &[Layer]) -> Footprint {
    let mut f = f.clone();
    for (n, pad) in f.pads.iter_mut().enumerate() {
        pad.at = pad.at + Point::mm(0.1, 0.0);
        // A hole without copper has none as long as the pad is no larger than the hole.
        if !matches!(pad.shape, PadShape::Custom { .. }) && pad.kind != PadKind::Unplated {
            pad.size = (pad.size.0 + mm(0.01), pad.size.1);
        }
        // KiCad keeps no number for a pad without copper, such as an opening for paste alone.
        if !pad.number.is_empty() {
            pad.number = format!("{}", n + 1).into();
        }
    }
    if f.pads.len() > 1 {
        f.pads.pop();
    }
    let silk = layers.iter().position(|l| &*l.name == "F.SilkS").unwrap();
    f.shapes.push(Shape {
        kind: ShapeKind::Line {
            start: Point::mm(-1.0, 0.0),
            end: Point::mm(1.0, 0.0),
        },
        width: mm(0.12),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: LayerId(silk as u8),
        net: NetId::NONE,
        src: None,
    });
    f
}

/// The first thing that differs between two footprints, in words.
fn difference(a: &Footprint, b: &Footprint) -> Option<String> {
    let first = |what: &str, x: String, y: String| {
        let at = x
            .bytes()
            .zip(y.bytes())
            .take_while(|(a, b)| a == b)
            .count()
            .saturating_sub(40);
        (x != y).then(|| {
            format!(
                "{what}: {} / {}",
                &x[at..(at + 120).min(x.len())],
                &y[at..(at + 120).min(y.len())]
            )
        })
    };
    let pads = |f: &Footprint| f.pads.iter().map(|p| format!("{p:?}")).collect::<Vec<String>>();
    let shapes = |f: &Footprint| f.shapes.iter().map(|p| format!("{p:?}")).collect::<Vec<String>>();
    let texts = |f: &Footprint| f.texts.iter().map(|p| format!("{p:?}")).collect::<Vec<String>>();
    let lists = [
        ("pads", pads(a), pads(b)),
        ("shapes", shapes(a), shapes(b)),
        ("texts", texts(a), texts(b)),
    ];
    for (what, x, y) in lists {
        if x.len() != y.len() {
            return Some(format!("{what}: {} / {}", x.len(), y.len()));
        }
        if let Some((x, y)) = x.iter().zip(&y).find(|(x, y)| x != y) {
            return first(what, x.clone(), y.clone());
        }
    }
    let rest = |f: &Footprint| {
        format!(
            "{:?}",
            Footprint {
                pads: vec![],
                shapes: vec![],
                texts: vec![],
                ..f.clone()
            }
        )
    };
    first("the rest", rest(a), rest(b))
}

fn read(text: &str, layers: &[Layer]) -> Footprint {
    parse_footprint(text.as_bytes().to_vec(), "F.kicad_mod".as_ref(), layers)
        .unwrap()
        .footprint
}

/// What a footprint is, without the numbers of the file it came from.
fn plain(f: &Footprint) -> Footprint {
    let mut f = f.clone();
    f.src = None;
    f.pads.iter_mut().for_each(|p| {
        p.src = None;
        if let PadShape::Custom { parts, .. } = &mut p.shape {
            parts.iter_mut().for_each(|s| s.src = None);
        }
    });
    f.shapes.iter_mut().for_each(|s| s.src = None);
    f.texts.iter_mut().for_each(|t| t.src = None);
    // A new drawing goes after the last of its kind, which need not be the last drawing of all.
    f.shapes.sort_by_cached_key(|s| format!("{s:?}"));
    let properties = f.properties.iter_mut().filter_map(|p| p.text.as_mut());
    properties.for_each(|t| t.src = None);
    f.zones.iter_mut().for_each(|z| Arc::make_mut(z).src = None);
    f
}

/// The layers of a board that KiCad makes, which libraries are read for.
fn layers() -> Vec<Layer> {
    let folder = Folder::new("layers");
    let path = folder.0.join("b.kicad_pcb");
    std::fs::write(&path, "(kicad_pcb (version 20260206))").unwrap();
    Arc::unwrap_or_clone(ecad_kicad::load_board(&path).unwrap().board.layers)
}

#[test]
fn a_3d_model_is_added_changed_and_taken_away() {
    let layers = layers();
    let model = |path: &str, z: f64| Model3d {
        path: path.into(),
        visible: true,
        opacity: 1.0,
        offset: [0.0, 0.5, z],
        scale: [1.0; 3],
        rotate: [0.0, 0.0, 90.0],
    };
    let mut part = read(SOIC, &layers);
    part.models = vec![model("${KIPRJMOD}/a.step", 0.0), model("b.step", 1.0)];
    let two = write_footprint(SOIC, &layers, &part).unwrap();
    assert_eq!(read(&two, &layers).models, part.models);
    // Everything before the models is as it was.
    assert!(
        two.starts_with(SOIC.trim_end().strip_suffix(')').unwrap().trim_end()),
        "{two}"
    );
    let mut part = read(&two, &layers);
    part.models[0].offset = [1.0, 0.0, 0.0];
    let changed = write_footprint(&two, &layers, &part).unwrap();
    assert_eq!(read(&changed, &layers).models, part.models);
    part.models.clear();
    assert_eq!(
        write_footprint(&two, &layers, &part).unwrap().trim_end(),
        SOIC.trim_end()
    );
}
