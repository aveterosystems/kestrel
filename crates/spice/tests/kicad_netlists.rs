//! Netlists of KiCad's own simulation demos and test schematics, against what `kicad-cli` writes
//! for them, line by line in any order.

mod common;

use common::{compare, corpus_schematics, netlist_of, normalised};

/// The schematics that differ from KiCad's netlist, and why.
const DIFFERENT: &[(&str, &str)] = &[
    (
        "q17",
        "kicad-cli 10.0.0 stops reading all_devices.lib partway and leaves models out",
    ),
    ("ibis", "IBIS models aren't read"),
];

#[test]
#[ignore = "needs KiCad's demos from scripts/corpus.sh and kicad-cli"]
fn netlists_are_as_kicad_writes_them() {
    let mut report = vec![];
    let mut failed = vec![];
    for path in corpus_schematics() {
        let name = path
            .parent()
            .and_then(|p| p.file_name())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let Some(theirs) = common::kicad_netlist(&path) else {
            report.push(format!("{name}: kicad-cli failed"));
            continue;
        };
        // A pulse without a period ends in ` 0 1` so that ngspice 46 doesn't repeat it, as newer KiCad
        // writes. Only pulses: a random source may end in ` 0 1` too.
        let ours: String = netlist_of(&path)
            .text(None)
            .lines()
            .map(|line| {
                let line = if line.contains("PULSE(") {
                    line.replace(" 0 1 )", " )")
                } else {
                    line.to_owned()
                };
                line + "\n"
            })
            .collect();
        let (missing, extra) = compare(&normalised(&theirs), &normalised(&ours));
        let lines = normalised(&theirs).len();
        report.push(format!(
            "{name}: {lines} lines, {} only in KiCad's, {} only in ours",
            missing.len(),
            extra.len()
        ));
        for line in &missing {
            report.push(format!("  - {line}"));
        }
        for line in &extra {
            report.push(format!("  + {line}"));
        }
        let known = DIFFERENT.iter().any(|(different, _)| *different == name);
        if !known && !(missing.is_empty() && extra.is_empty()) {
            failed.push(name);
        }
    }
    println!("{}", report.join("\n"));
    assert!(failed.is_empty(), "differ from KiCad: {failed:?}");
}
