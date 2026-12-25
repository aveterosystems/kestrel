//! Layers as pictures: how much differs, and how far it is from an edge of the other picture.

use std::path::Path;
use std::time::Instant;

use ecad_fab::{Options, Set};
use ecad_model::{Layer, LayerKind};

use crate::exports::{self, Export, gaps};
use crate::reader::areas::{self, Difference};
use crate::reader::gerber;

/// Micrometres. KiCad's own curves are up to 5 µm off where it makes polygons of them.
const CLOSE: f64 = 7.0;

#[derive(Default)]
struct Tally {
    layers: usize,
    alike: usize,
    explained: usize,
    /// What nothing explains, and every fault that the reader finds in our files.
    open: Vec<String>,
}

#[test]
#[ignore = "needs KiCad and its demo boards"]
fn gerbers_show_the_same() {
    let mut tally = Tally::default();
    for export in exports::all() {
        let Ok(loaded) = ecad_kicad::load_board(&export.board()) else {
            println!("== {} cannot be read", export.name);
            continue;
        };
        let file = std::fs::read_to_string(export.board()).unwrap();
        let options = exports::options(&file);
        let start = Instant::now();
        let set = exports::ours(&export, &loaded.board, &options);
        println!("== {} {:.2?}", export.name, start.elapsed());
        keep(&export, &set);
        for layer in loaded.board.layers.iter() {
            let Some((ours, theirs)) = pair(&set, layer, export.gerber(layer)) else {
                continue;
            };
            let mut d = tally.compare(&export, layer, &ours, &theirs);
            if d.distance > CLOSE && matches!(layer.kind, LayerKind::Mask | LayerKind::Paste) {
                let older = ecad_fab::make(&exports::as_older(&loaded.board, layer.kind), &options);
                if let Some((ours, _)) = pair(&older, layer, export.gerber(layer)) {
                    println!(
                        "  {:<12} {:.1} µm, now with corners as in 10.0.0",
                        layer.name, d.distance
                    );
                    d = tally.compare(&export, layer, &ours, &theirs);
                }
            }
            let why = gaps::known(&export.name, &file, &loaded.board, layer, d.distance);
            tally.count(&export, layer, &d, &why);
        }
    }
    let Tally {
        layers,
        alike,
        explained,
        open,
    } = tally;
    println!(
        "{layers} layers: {alike} alike, {explained} explained, {} not",
        open.len()
    );
    assert!(open.is_empty(), "{open:#?}");
}

/// The origin of the drill files, five decimals, and silkscreen cut off at the openings of the mask.
#[test]
#[ignore = "needs KiCad and its demo boards"]
fn settings_work_as_they_do_in_kicad() {
    let folder = "gerbers-set";
    let settings = ["--subtract-soldermask", "--use-drill-file-origin", "--precision", "5"];
    let chosen = ["complex_hierarchy", "interf_u", "pic_programmer", "video"];
    let mut tally = Tally::default();
    for export in exports::all() {
        if !export.name.starts_with("demos") || !chosen.iter().any(|c| export.name.ends_with(c)) {
            continue;
        }
        export.gerbers_with(&settings, folder);
        let loaded = ecad_kicad::load_board(&export.board()).unwrap();
        let file = std::fs::read_to_string(export.board()).unwrap();
        let options = Options {
            origin: exports::drill_origin(&file),
            decimals: 5,
            cut_silk: true,
            ..exports::options(&file)
        };
        let set = ecad_fab::make(&loaded.board, &options);
        for layer in loaded.board.layers.iter() {
            if let Some((ours, theirs)) = pair(&set, layer, export.gerber_in(folder, layer)) {
                let d = tally.compare(&export, layer, &ours, &theirs);
                let why = gaps::known(&export.name, &file, &loaded.board, layer, d.distance);
                tally.count(&export, layer, &d, &why);
            }
        }
    }
    println!("{} layers, {} alike", tally.layers, tally.alike);
    assert!(tally.open.is_empty() && tally.layers > 0, "{:#?}", tally.open);
}

impl Tally {
    fn compare(&mut self, export: &Export, layer: &Layer, ours: &str, theirs: &str) -> Difference {
        let theirs = gerber::read(theirs);
        if ours.is_empty() {
            return areas::difference(&[], &theirs.area());
        }
        let ours = gerber::read(ours);
        let faults = ours.faults.iter().take(3);
        self.open
            .extend(faults.map(|f| format!("{} {}: {f}", export.name, layer.name)));
        areas::difference(&ours.area(), &theirs.area())
    }

    fn count(&mut self, export: &Export, layer: &Layer, d: &Difference, why: &[&str]) {
        self.layers += 1;
        if d.distance <= CLOSE {
            self.alike += 1;
            return;
        }
        let line = format!(
            "{:<12} {:.4}% +{:.4} -{:.4} mm² {:.1} µm at {:.3},{:.3}: {}",
            layer.name,
            d.share * 100.0,
            d.extra,
            d.missing,
            d.distance,
            d.at.0,
            d.at.1,
            why.join(", ")
        );
        println!("  {line}");
        if why.is_empty() {
            self.open.push(format!("{} {line}", export.name));
        } else {
            self.explained += 1;
        }
    }
}

/// Our file and KiCad's. `None` when neither draws anything, as then we make no file.
fn pair(set: &Set, layer: &Layer, theirs: Option<String>) -> Option<(String, String)> {
    let theirs = theirs?;
    let ours = set.files.iter().find(|f| f.name == exports::file_name(layer));
    match ours {
        Some(ours) => Some((ours.text().to_owned(), theirs)),
        None if gerber::read(&theirs).area().is_empty() => None,
        None => Some((String::new(), theirs)),
    }
}

/// Writes our files into the folder `DUMP`, to look at them.
fn keep(export: &Export, set: &Set) {
    let Some(folder) = std::env::var_os("DUMP") else {
        return;
    };
    let folder = Path::new(&folder).join(&export.name);
    std::fs::create_dir_all(&folder).unwrap();
    for file in &set.files {
        std::fs::write(folder.join(&file.name), &file.contents).unwrap();
    }
}
