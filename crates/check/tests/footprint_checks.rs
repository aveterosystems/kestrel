//! The checks of the footprint editor on every footprint of KiCad's own libraries, which KiCad's library rules keep
//! clean of what they look for.
//!
//! Run with `cargo test --release -- --ignored`.

use std::path::PathBuf;
use std::sync::Arc;

use ecad_check::footprint::check;

#[test]
#[ignore = "needs KiCad's libraries"]
fn kicad_libraries_pass_the_footprint_checks() {
    let root = PathBuf::from("/Applications/KiCad/KiCad.app/Contents/SharedSupport/footprints");
    let folder = std::env::temp_dir().join(format!("footprint-checks-all-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("b.kicad_pcb"), "(kicad_pcb (version 20260206))").unwrap();
    let layers = Arc::unwrap_or_clone(
        ecad_kicad::load_board(&folder.join("b.kicad_pcb"))
            .unwrap()
            .board
            .layers,
    );
    let mut files = Vec::new();
    for library in std::fs::read_dir(&root).unwrap() {
        for file in std::fs::read_dir(library.unwrap().path()).unwrap() {
            files.push(file.unwrap().path());
        }
    }
    files.sort();
    let mut by_text = std::collections::BTreeMap::<String, Vec<String>>::new();
    let mut with_findings = 0;
    for path in &files {
        let Ok(read) = ecad_kicad::load_footprint(path, &layers) else {
            continue;
        };
        let found = check(&read.footprint, &layers);
        let name = path.file_name().unwrap().to_string_lossy();
        assert!(!CLEAN.contains(&&*name) || found.is_empty(), "{name}: {found:?}");
        with_findings += usize::from(!found.is_empty());
        for finding in found {
            let words = finding
                .text
                .split(" pad")
                .next()
                .unwrap_or("")
                .replace(|c: char| c.is_ascii_digit(), "#");
            by_text
                .entry(words)
                .or_default()
                .push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    let report: Vec<String> = by_text
        .iter()
        .map(|(text, names)| {
            format!(
                "{} × {text} e.g. {}",
                names.len(),
                names[..names.len().min(4)].join(", ")
            )
        })
        .collect();
    println!(
        "{} footprints, {with_findings} with findings\n{}",
        files.len(),
        report.join("\n")
    );
    // What is found is there: logos and gauges without a courtyard, an exposed pad that runs into a pin, silkscreen
    // that reaches 0.04 mm into a pad. Nearly all footprints have none of it.
    assert!(
        with_findings * 25 < files.len(),
        "{with_findings} of {} footprints:\n{}",
        files.len(),
        report.join("\n")
    );
}

/// Footprints that are used everywhere, which have nothing wrong with them.
const CLEAN: [&str; 6] = [
    "SOIC-8_3.9x4.9mm_P1.27mm.kicad_mod",
    "QFN-16-1EP_3x3mm_P0.5mm_EP1.45x1.45mm.kicad_mod",
    "R_0603_1608Metric.kicad_mod",
    "C_0402_1005Metric.kicad_mod",
    "SOT-23.kicad_mod",
    "PinHeader_1x04_P2.54mm_Vertical.kicad_mod",
];
