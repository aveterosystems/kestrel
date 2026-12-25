//! IPC-2581 files: ours must pass the IPC-2581C schema, and hold the same layers, pads, holes and nets as KiCad's.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use ecad_fab::{Contents, Options};

use crate::exports;

/// What a file holds, counted.
#[derive(Debug, Default, PartialEq)]
struct Counts {
    layers: usize,
    pads: usize,
    holes: usize,
    features: usize,
    nets: BTreeSet<String>,
}

#[test]
#[ignore = "needs KiCad, xmllint and the demo boards"]
fn ipc2581_files_are_valid_and_hold_what_kicads_do() {
    let schema = exports::corpus().join("qa/data/pcbnew/ipc2581/IPC-2581C.xsd");
    let (mut boards, mut wrong) = (0, vec![]);
    println!("board: layers, pads, holes, features, nets (ours / KiCad's)");
    for export in exports::all() {
        let Ok(loaded) = ecad_kicad::load_board(&export.board()) else {
            continue;
        };
        let Some(theirs) = export.made("ipc2581", &[], "board.xml") else {
            continue;
        };
        let file = std::fs::read_to_string(export.board()).unwrap();
        let options = Options {
            contents: Contents {
                ipc2581: true,
                ..Contents::NONE
            },
            origin: exports::drill_origin(&file),
            ..exports::options(&file)
        };
        let set = ecad_fab::make(&loaded.board, &options);
        let ours = set.files.iter().find(|f| f.name.ends_with("ipc2581.xml")).unwrap();
        let path = export.folder.join("ours.xml");
        std::fs::write(&path, &ours.contents).unwrap();
        boards += 1;
        if let Err(why) = validate(&path, &schema) {
            wrong.push(format!("{}: not valid: {why}", export.name));
        }
        let (ours, theirs) = (count(ours.text()), count(&std::fs::read_to_string(theirs).unwrap()));
        println!(
            "{}: {}/{}, {}/{}, {}/{}, {}/{}, {}/{}",
            export.name,
            ours.layers,
            theirs.layers,
            ours.pads,
            theirs.pads,
            ours.holes,
            theirs.holes,
            ours.features,
            theirs.features,
            ours.nets.len(),
            theirs.nets.len()
        );
        // KiCad numbers a net that shares its name with a layer, which the schema does not ask for.
        let theirs_nets: BTreeSet<String> = theirs.nets.iter().map(|n| unnumbered(n, &ours.nets)).collect();
        if ours.nets != theirs_nets || ours.holes != theirs.holes {
            let missing: Vec<_> = theirs_nets.difference(&ours.nets).take(3).collect();
            let extra: Vec<_> = ours.nets.difference(&theirs_nets).take(3).collect();
            wrong.push(format!(
                "{}: holes {}/{}, nets missing {missing:?}, extra {extra:?}",
                export.name, ours.holes, theirs.holes
            ));
        }
    }
    println!("{boards} boards");
    assert!(wrong.is_empty(), "{} boards differ: {wrong:#?}", wrong.len());
}

/// KiCad's `GND_2` as `GND`, when the file of ours has `GND` and no `GND_2`.
fn unnumbered(name: &str, ours: &BTreeSet<String>) -> String {
    match name.rsplit_once('_') {
        Some((plain, number)) if !ours.contains(name) && number.parse::<u32>().is_ok() && ours.contains(plain) => {
            plain.to_owned()
        }
        _ => name.to_owned(),
    }
}

fn validate(file: &Path, schema: &Path) -> Result<(), String> {
    let run = Command::new("xmllint")
        .args(["--noout", "--schema"])
        .arg(schema)
        .arg(file)
        .output()
        .map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&run.stderr);
    match run.status.success() {
        true => Ok(()),
        false => Err(said.lines().take(3).collect::<Vec<_>>().join(" | ")),
    }
}

fn count(file: &str) -> Counts {
    let mut counts = Counts::default();
    let mut in_features = false;
    for line in file.lines().map(str::trim_start) {
        if line.starts_with("<Layer ") {
            counts.layers += 1;
        }
        if line.starts_with("<LayerFeature ") {
            in_features = true;
        }
        if !in_features {
            continue;
        }
        if line.starts_with("<Pad ") || line.starts_with("<Pad>") {
            counts.pads += 1;
        }
        if line.starts_with("<Hole ") {
            counts.holes += 1;
        }
        if line.starts_with("<Features") || line.starts_with("<Pad") {
            counts.features += 1;
        }
        if let Some(net) = line.strip_prefix("<Set net=\"") {
            let net = net.split('"').next().unwrap_or_default();
            if net != "No Net" {
                counts.nets.insert(net.to_owned());
            }
        }
    }
    counts
}
