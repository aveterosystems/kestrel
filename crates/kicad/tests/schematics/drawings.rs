//! Texts and shapes of a sheet against what KiCad plots.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use ecad_kicad::load_schematic;
use ecad_model::*;

use crate::common::*;
use crate::plotted::Plotted;
use crate::report;

#[test]
#[ignore = "needs the corpus and KiCad"]
fn sheets_look_as_kicad_plots_them() {
    let (folder, sheets) = copied_sheets();
    let wrong = Mutex::new(BTreeMap::new());
    let (texts, shapes) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each(&sheets, |path| {
        let Ok(l) = load_schematic(path) else { return };
        let to = path.with_extension("svgs");
        let Some(svg) = kicad_plot(path, &to) else { return };
        let mut comparison = Comparison {
            texts: svg_texts(&svg),
            plot: Plotted::read(&std::fs::read_to_string(&svg).unwrap()),
            texts_compared: 0,
            shapes_compared: 0,
            off: Vec::new(),
        };
        std::fs::remove_dir_all(&to).unwrap();
        comparison.compare_sheet(&l.schematic.sheets[0]);
        texts.fetch_add(comparison.texts_compared, Relaxed);
        shapes.fetch_add(comparison.shapes_compared, Relaxed);
        if !comparison.off.is_empty() {
            let name = shown(path.strip_prefix(&folder.0).unwrap());
            wrong.lock().unwrap().insert(name, comparison.off);
        }
    });
    println!("{texts:?} texts and {shapes:?} shapes compared");
    // KiCad turns the simulation settings of KiCad 6 into values, and 10.0.0 loses a value when a field differs
    // from it only in case.
    let known = [
        "legacy_sources.kicad_sch",
        "issue13431.kicad_sch",
        "issue23952.kicad_sch",
    ];
    report(&wrong.into_inner().unwrap(), &known);
}

/// The plot of the top sheet, in the folder `to`.
fn kicad_plot(path: &Path, to: &Path) -> Option<PathBuf> {
    let args = [
        "sch",
        "export",
        "svg",
        "-e",
        "-n",
        "--default-font",
        "KiCad Font",
        "-o",
        to.to_str().unwrap(),
        path.to_str().unwrap(),
    ];
    let svg = to.join(path.with_extension("svg").file_name().unwrap());
    (kicad(&args) && svg.exists()).then_some(svg)
}

/// What KiCad plotted of one sheet, and how the sheet here differs from it.
struct Comparison {
    texts: Vec<(String, Vec<Point>)>,
    plot: Plotted,
    texts_compared: usize,
    shapes_compared: usize,
    off: Vec<String>,
}

impl Comparison {
    fn compare_sheet(&mut self, sheet: &Sheet) {
        for s in sheet.shapes.iter() {
            self.compare_shape("shape", s, |p| p);
        }
        for picture in sheet.pictures.iter() {
            let Rect { min: a, max: b } = picture.area();
            let around = ShapeKind::Rect { a, b, radius: 0 };
            self.shapes_compared += 1;
            if !self.plot.has(&around, |p| p) {
                self.off.push(format!("picture {picture:?} {around:?}"));
            }
        }
        for t in sheet.texts.iter() {
            self.compare_text("text", &t.text, t, 0.7);
        }
        for table in sheet.tables.iter() {
            for s in table.shapes() {
                self.compare_shape("table", &s, |p| p);
            }
            for t in (0..table.cells.len()).filter_map(|n| table.text(n)) {
                self.compare_text("cell", &t.text, &t, 0.7);
            }
        }
        for l in sheet.labels.iter() {
            let t = SchText {
                text: l.text.clone(),
                at: l.at,
                angle: l.angle,
                style: l.style.clone(),
                visible: true,
                boxed: None,
                src: None,
            };
            // Labels stand off from their wire, and some have a flag round them.
            self.compare_text("label", &t.text, &t, 2.0);
        }
        for p in sheet.children.iter().flat_map(|c| &c.properties) {
            let words = match &*p.name {
                "Sheetfile" => format!("File: {}", p.text.text),
                _ => p.text.text.to_string(),
            };
            self.compare_text("sheet", &words, &p.text, 0.7);
        }
        for s in sheet.symbols.iter() {
            if let Some(def) = s.def.map(|n| &sheet.library[n]) {
                self.compare_properties(s, def);
                self.compare_body(s, def);
            }
        }
    }

    fn compare_properties(&mut self, s: &Symbol, def: &SymbolDef) {
        let name = &s.instances[0].reference;
        let many = def.units.iter().any(|u| u.unit > 1);
        for p in &s.properties {
            let mut words = p.text.text.to_string();
            if &*p.name == "Reference" {
                words = name.to_string();
                let letter = char::from_u32('A' as u32 + s.instances[0].unit - 1);
                let full = format!("{name}{}", letter.unwrap());
                // KiCad leaves the letter out in a lower sheet that is opened on its own.
                if many && self.texts.iter().any(|(t, _)| *t == full) {
                    words = full;
                }
            }
            // KiCad rewrites the simulation settings of older versions.
            if p.name.starts_with("Sim.") || &*p.name == "Spice_Model" {
                continue;
            }
            self.compare_text(&format!("{name} {}", p.name), &words, &p.text, 0.7);
        }
    }

    /// The shapes and the pins of the unit and body that a symbol shows.
    fn compare_body(&mut self, s: &Symbol, def: &SymbolDef) {
        let name = &s.instances[0].reference;
        let shown = |u: &&UnitDef| (u.unit == 0 || u.unit == s.instances[0].unit) && (u.body == 0 || u.body == s.body);
        for u in def.units.iter().filter(shown) {
            for one in &u.shapes {
                let what = format!("{name} {} {:?}", s.place.angle, s.mirror);
                self.compare_shape(&what, one, |p| s.apply(p));
            }
            let plain = |p: &&PinDef| p.visible && p.shape == PinShape::Line && p.length > 0;
            for p in u.pins.iter().filter(plain) {
                let end = p.at + Point::new(p.length, 0).rotated(p.angle);
                let line = SchShape {
                    kind: ShapeKind::Line { start: p.at, end },
                    width: 0,
                    style: LineStyle::Solid,
                    fill: SchFill::None,
                    colour: None,
                    src: None,
                };
                self.compare_shape(&format!("{name} pin {}", p.number), &line, |p| s.apply(p));
            }
        }
    }

    /// `limit` is how far the text may be off, in letters.
    fn compare_text(&mut self, what: &str, words: &str, t: &SchText, limit: f64) {
        let marked = ["${", "~{", "^{", "_{", "\n"].iter().any(|m| words.contains(m));
        let plain = t.visible && t.style.face.is_none() && t.boxed.is_none() && !marked;
        if !plain || words.trim() != words || words.is_empty() {
            return;
        }
        self.texts_compared += 1;
        let words = words.replace("{slash}", "/");
        // Some fields show their name as well.
        let named = format!("{}: {words}", what.rsplit(' ').next().unwrap());
        let same = self.texts.iter().filter(|(s, _)| *s == words || *s == named);
        let by = same
            .map(|(_, p)| off_by(p, t.at, t.angle, &t.style))
            .min_by(f64::total_cmp);
        if by.is_none_or(|by| by > limit) {
            self.off.push(format!(
                "{what} {words:?} at {:?} {} {:?} off by {by:?}",
                t.at, t.angle, t.style
            ));
        }
    }

    /// `put` moves a point of the shape to its place on the sheet.
    fn compare_shape(&mut self, what: &str, s: &SchShape, put: impl Fn(Point) -> Point) {
        if s.width < 0 && s.fill == SchFill::None || s.style != LineStyle::Solid {
            return;
        }
        self.shapes_compared += 1;
        if !self.plot.has(&s.kind, put) {
            self.off.push(format!("{what} {:?}", s.kind));
        }
    }
}
