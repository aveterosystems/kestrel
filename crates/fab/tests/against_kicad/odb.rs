//! ODB++ products: the same layers in the matrix, the same parts and nets as KiCad's, and copper with features.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;

use ecad_fab::{Contents, Options};
use flate2::read::GzDecoder;

use crate::exports;

/// What a product holds, counted.
#[derive(Debug, Default)]
struct Counts {
    /// Layers in the matrix, by type.
    layers: BTreeMap<String, usize>,
    /// Features on each copper layer, from the top.
    copper: Vec<usize>,
    parts: usize,
    nets: BTreeSet<String>,
    points: usize,
}

#[test]
#[ignore = "needs KiCad and the demo boards"]
fn odb_products_hold_what_kicads_do() {
    let (mut boards, mut wrong) = (0, vec![]);
    println!("board: layers, parts, nets, netlist points, copper features (ours / KiCad's)");
    for export in exports::all() {
        let Ok(loaded) = ecad_kicad::load_board(&export.board()) else {
            continue;
        };
        let Some(theirs) = export.made("odb", &["--compression", "none"], "odb") else {
            continue;
        };
        let file = std::fs::read_to_string(export.board()).unwrap();
        let options = Options {
            contents: Contents {
                odb: true,
                ..Contents::NONE
            },
            origin: exports::drill_origin(&file),
            ..exports::options(&file)
        };
        let set = ecad_fab::make(&loaded.board, &options);
        let Some(ours) = set.files.iter().find(|f| f.name.ends_with("odb.tgz")) else {
            wrong.push(format!("{}: no product, {:?}", export.name, set.findings));
            continue;
        };
        boards += 1;
        let ours = count(&unpacked(&ours.contents));
        let theirs = count(&read_folder(&theirs));
        let layers = |c: &Counts| c.layers.values().sum::<usize>();
        println!(
            "{}: {}/{}, {}/{}, {}/{}, {}/{}, {:?}/{:?}",
            export.name,
            layers(&ours),
            layers(&theirs),
            ours.parts,
            theirs.parts,
            ours.nets.len(),
            theirs.nets.len(),
            ours.points,
            theirs.points,
            ours.copper,
            theirs.copper
        );
        let copper = |c: &Counts| {
            c.layers
                .iter()
                .filter(|(k, _)| is_copper(k))
                .map(|(_, n)| n)
                .sum::<usize>()
        };
        if ours.parts != theirs.parts || ours.nets != theirs.nets || copper(&ours) != copper(&theirs) {
            let missing: Vec<_> = theirs.nets.difference(&ours.nets).take(3).collect();
            let extra: Vec<_> = ours.nets.difference(&theirs.nets).take(3).collect();
            let parts = (ours.parts, theirs.parts);
            wrong.push(format!(
                "{}: parts {parts:?}, nets missing {missing:?}, extra {extra:?}",
                export.name
            ));
        }
        if ours
            .copper
            .iter()
            .zip(&theirs.copper)
            .any(|(a, b)| (*a == 0) != (*b == 0))
        {
            wrong.push(format!(
                "{}: copper {:?} / {:?}",
                export.name, ours.copper, theirs.copper
            ));
        }
    }
    println!("{boards} boards");
    assert!(wrong.is_empty(), "{} boards differ: {wrong:#?}", wrong.len());
}

fn is_copper(kind: &str) -> bool {
    matches!(kind, "SIGNAL" | "POWER_GROUND" | "MIXED")
}

/// Every file of the product, by its path below the product's own folder.
type Files = BTreeMap<String, String>;

fn unpacked(tgz: &[u8]) -> Files {
    let mut tar = vec![];
    GzDecoder::new(tgz).read_to_end(&mut tar).unwrap();
    let mut files = Files::new();
    let mut at = 0;
    while at + 512 <= tar.len() && tar[at] != 0 {
        let header = &tar[at..at + 512];
        let name = String::from_utf8_lossy(&header[..100])
            .trim_end_matches('\0')
            .to_owned();
        let size = usize::from_str_radix(std::str::from_utf8(&header[124..135]).unwrap(), 8).unwrap();
        let contents = String::from_utf8_lossy(&tar[at + 512..at + 512 + size]).into_owned();
        if header[156] == b'0' {
            let inside = name.split_once('/').map_or(name.clone(), |(_, rest)| rest.to_owned());
            files.insert(inside, contents);
        }
        at += 512 + size.next_multiple_of(512);
    }
    files
}

fn read_folder(folder: &Path) -> Files {
    let mut files = Files::new();
    let mut stack = vec![folder.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let inside = path.strip_prefix(folder).unwrap().to_string_lossy().into_owned();
                files.insert(inside, std::fs::read_to_string(&path).unwrap_or_default());
            }
        }
    }
    files
}

fn count(files: &Files) -> Counts {
    let mut counts = Counts::default();
    let matrix = files.get("matrix/matrix").map_or("", String::as_str);
    let mut copper_names = vec![];
    for block in matrix.split("LAYER {").skip(1) {
        let field = |key: &str| {
            block
                .lines()
                .find_map(|l| l.trim().strip_prefix(key))
                .unwrap_or("")
                .to_owned()
        };
        let kind = field("TYPE=");
        if is_copper(&kind) {
            copper_names.push(field("NAME=").to_lowercase());
        }
        *counts.layers.entry(kind).or_default() += 1;
    }
    for name in copper_names {
        let features = files
            .get(&format!("steps/pcb/layers/{name}/features"))
            .map_or("", String::as_str);
        let number = features
            .lines()
            .find_map(|l| l.strip_prefix("F "))
            .and_then(|n| n.trim().parse().ok());
        counts.copper.push(number.unwrap_or(0));
    }
    for side in ["comp_+_top", "comp_+_bot"] {
        let parts = files
            .get(&format!("steps/pcb/layers/{side}/components"))
            .map_or("", String::as_str);
        counts.parts += parts.lines().filter(|l| l.starts_with("CMP ")).count();
    }
    let netlist = files
        .get("steps/pcb/netlists/cadnet/netlist")
        .map_or("", String::as_str);
    for line in netlist.lines() {
        if let Some((_, name)) = line.strip_prefix('$').and_then(|l| l.split_once(' ')) {
            if name.trim() != "$NONE$" {
                counts.nets.insert(name.trim().to_owned());
            }
        } else if line.starts_with(|c: char| c.is_ascii_digit()) {
            counts.points += 1;
        }
    }
    counts
}
