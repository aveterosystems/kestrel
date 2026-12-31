//! KiCad's simulation demos and test schematics, their netlists, and `kicad-cli`.

// Each test has its own need of these.
#![allow(dead_code)]

pub mod sheet;

use std::path::{Path, PathBuf};
use std::process::Command;

use ecad_kicad::{KicadFolders, load_schematic};
use ecad_nets::Nets;
use ecad_spice::{Netlist, Project};

pub fn corpus() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    std::env::var("ECAD_CORPUS").map_or_else(|_| Path::new(&home).join(".cache/ecad-corpus"), PathBuf::from)
}

/// The top sheet of every project among KiCad's simulation demos and SPICE test schematics.
pub fn corpus_schematics() -> Vec<PathBuf> {
    let kicad = corpus().join("kicad");
    let folders = [
        "qa/data/eeschema/spice_netlists",
        "demos/simulation",
        "demos/simulation/power_supplies",
    ];
    let mut found = vec![];
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(kicad.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            let Ok(files) = std::fs::read_dir(&dir) else { continue };
            for file in files.flatten().map(|f| f.path()) {
                let is_top =
                    file.extension().is_some_and(|e| e == "kicad_pro") && file.with_extension("kicad_sch").exists();
                if is_top {
                    found.push(file.with_extension("kicad_sch"));
                }
            }
        }
    }
    found.sort();
    found
}

pub fn kicad_cli() -> Option<PathBuf> {
    let installed = Path::new("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli");
    if installed.exists() {
        return Some(installed.to_owned());
    }
    Command::new("kicad-cli")
        .arg("version")
        .output()
        .ok()
        .map(|_| PathBuf::from("kicad-cli"))
}

/// What `kicad-cli sch export netlist --format spice` writes.
pub fn kicad_netlist(schematic: &Path) -> Option<String> {
    let out = std::env::temp_dir().join(format!("ecad-spice-{}.cir", std::process::id()));
    let status = Command::new(kicad_cli()?)
        .args(["sch", "export", "netlist", "--format", "spice", "-o"])
        .arg(&out)
        .arg(schematic)
        .output()
        .ok()?;
    // It fails when a part's model has a problem, but writes the netlist all the same.
    let _ = status;
    let text = std::fs::read_to_string(&out).ok();
    let _ = std::fs::remove_file(&out);
    text
}

pub fn project_of(schematic: &Path) -> Project {
    Project {
        folder: schematic.parent().unwrap().to_owned(),
        shared_symbols: KicadFolders::installed().map(|f| f.shared.join("symbols")),
    }
}

pub fn netlist_of(schematic: &Path) -> Netlist {
    let loaded = load_schematic(schematic).expect("the schematic reads");
    let nets = Nets::build(&loaded.schematic);
    Netlist::read(&loaded.schematic, &nets, &project_of(schematic))
}

/// The lines of a netlist with `+` lines joined, spaces made single, and sorted.
pub fn normalised(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        match (line.strip_prefix('+'), lines.last_mut()) {
            (Some(more), Some(last)) => {
                last.push(' ');
                last.push_str(more.trim());
            }
            _ if line.is_empty() => {}
            _ => lines.push(line),
        }
    }
    lines.sort();
    lines
}

/// The lines only in the first, and those only in the second.
pub fn compare(theirs: &[String], ours: &[String]) -> (Vec<String>, Vec<String>) {
    let mut missing = vec![];
    let mut extra: Vec<String> = ours.to_vec();
    for line in theirs {
        match extra.iter().position(|l| l == line) {
            Some(at) => {
                extra.remove(at);
            }
            None => missing.push(line.clone()),
        }
    }
    (missing, extra)
}
