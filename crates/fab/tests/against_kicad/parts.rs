//! The parts list beside the bill of materials that KiCad makes of the schematic of the same project.
//!
//! KiCad has no list of a board on its command line. Where board and schematic say different things of a part, the two
//! lists differ rightly, so only parts on which they agree are compared.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use ecad_fab::{Column, ListChoice, PartsList, Review};

use crate::exports;

/// Projects with a schematic beside the board, and properties that their parts have.
/// Parts of CM5_MINIMA_3 have `LCSC` or `LCSC Part`, which are one column here and two in KiCad.
const PROJECTS: [(&str, &[&str]); 8] = [
    ("stickhub/StickHub", &["MPN"]),
    ("openair-max/One-Air-Max", &["LCSC Part", "MANUFACTURER_PART_NUMBER"]),
    ("cm5_minima/CM5_MINIMA_3", &["LCSC"]),
    ("royalblue54L_feather/RoyalBlue54L-Feather", &["LCSC"]),
    ("video/video", &[]),
    ("tiny_tapeout/tinytapeout-demo", &["MPN", "JLC"]),
    ("vme-wren/vme-wren", &["Manufacturer Part Number"]),
    (
        "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
        &["MPN", "Manufacturer"],
    ),
];

/// What a line says beside its references: value, footprint, the properties, and whether it is not fitted.
type Kind = Vec<String>;

#[test]
#[ignore = "needs KiCad and its demo projects"]
fn the_list_groups_as_kicad_does() {
    let demos = exports::corpus().join("demos");
    let mut wrong = vec![];
    for (project, properties) in PROJECTS {
        let Ok(loaded) = ecad_kicad::load_board(&demos.join(project).with_extension("kicad_pcb")) else {
            println!("{project}: no board");
            continue;
        };
        let theirs = kicad(&demos, project, properties);
        let properties = properties.iter().map(|name| Column::Property((*name).into()));
        let fixed = [Column::Value, Column::Footprint];
        let columns = fixed.into_iter().chain(properties).chain([Column::DoNotFit]).collect();
        let choice = ListChoice {
            columns,
            ..Default::default()
        };
        let list = PartsList::new(&loaded.board, &choice, None);
        let ours: Vec<(Vec<String>, Kind)> = list
            .lines
            .into_iter()
            .map(|line| (line.references, line.texts))
            .collect();
        let (mine, other) = (by_part(&ours), by_part(&theirs));
        let agreed: BTreeSet<&str> = mine
            .iter()
            .filter(|(part, kind)| other.get(*part) == Some(*kind))
            .map(|(part, _)| *part)
            .collect();
        let (left, right) = (only(&ours, &agreed), only(&theirs, &agreed));
        println!(
            "{project}: {} parts on the board, {} in the schematic, {} say the same, in {} lines",
            mine.len(),
            other.len(),
            agreed.len(),
            left.len()
        );
        for (part, kind) in mine.iter().filter(|(part, _)| !agreed.contains(*part)).take(5) {
            println!(
                "  {part}: {kind:?} on the board, {:?} in the schematic",
                other.get(part)
            );
        }
        if left != right || agreed.is_empty() {
            wrong.push(format!(
                "{project}: {:#?}",
                left.symmetric_difference(&right).take(4).collect::<Vec<_>>()
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Prints what is said of real lists and how long that takes. `WORDS=1` prints every sentence.
#[test]
#[ignore = "a timing, needs the demo projects, run with --release --nocapture"]
fn lists_and_doubts_of_real_projects() {
    let demos = exports::corpus().join("demos");
    for (project, _) in PROJECTS {
        let Ok(loaded) = ecad_kicad::load_board(&demos.join(project).with_extension("kicad_pcb")) else {
            continue;
        };
        let start = Instant::now();
        let list = PartsList::new(&loaded.board, &ListChoice::default(), None);
        let listed = start.elapsed();
        let review = Review::new(&loaded.board, &list);
        println!(
            "{project}: {} parts in {} lines in {listed:.1?}, {} in doubt in {:.1?}{}",
            loaded.board.footprints.len(),
            list.lines.len(),
            review.doubts.len(),
            start.elapsed() - listed,
            if review.has_no_numbers { ", no part numbers" } else { "" }
        );
        if std::env::var_os("WORDS").is_some() {
            for (line, doubts) in &review.doubts {
                println!("  {}: {}", list.lines[*line].references[0], doubts.join(" "));
            }
        }
    }
}

fn by_part(lines: &[(Vec<String>, Kind)]) -> BTreeMap<&str, &Kind> {
    let parts = lines
        .iter()
        .flat_map(|(references, kind)| references.iter().map(move |r| (r.as_str(), kind)));
    parts.collect()
}

/// The lines with only these parts, each in the order it has them.
fn only<'a>(lines: &'a [(Vec<String>, Kind)], parts: &BTreeSet<&str>) -> BTreeSet<(Vec<&'a str>, &'a Kind)> {
    let kept = lines.iter().map(|(references, kind)| {
        let references = references.iter().map(String::as_str).filter(|r| parts.contains(r));
        (references.collect::<Vec<_>>(), kind)
    });
    kept.filter(|(references, _)| !references.is_empty()).collect()
}

/// KiCad's own list, made of a copy and kept for the next run.
fn kicad(demos: &Path, project: &str, properties: &[&str]) -> Vec<(Vec<String>, Kind)> {
    let copy = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kicad-parts").join(project);
    let file = copy.with_extension("csv");
    if !file.exists() {
        let (from, to) = (demos.join(project), copy.parent().unwrap());
        copy_folder(from.parent().unwrap(), to);
        let fields = [&["Value", "Footprint"], properties, &["DNP"]].concat().join(",");
        let run = Command::new(exports::kicad_cli())
            .args(["sch", "export", "bom", "--ref-range-delimiter", ""])
            .args([
                "--fields",
                &format!("Reference,{fields}"),
                "--group-by",
                &fields,
                "--labels",
                "",
            ])
            .arg("-o")
            .args([&file, &copy.with_extension("kicad_sch")])
            .output()
            .expect("kicad-cli does not run");
        assert!(
            run.status.success(),
            "{project}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
    }
    let text = std::fs::read_to_string(&file).unwrap();
    rows(&text).into_iter().skip(1).map(line).collect()
}

fn line(mut row: Vec<String>) -> (Vec<String>, Kind) {
    let references = row.remove(0).split(',').map(str::to_owned).collect();
    if let Some(library_and_name) = row.get_mut(1) {
        *library_and_name = library_and_name.rsplit(':').next().unwrap_or("").to_owned();
    }
    // Three letters for the same.
    for text in row.iter_mut().filter(|text| *text == "DNP") {
        *text = "DNF".to_owned();
    }
    (references, row)
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let (path, to): (PathBuf, PathBuf) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy_folder(&path, &to);
        } else if path.extension().is_some_and(|e| e == "kicad_sch" || e == "kicad_pro") {
            std::fs::copy(&path, &to).unwrap();
        }
    }
}

/// The rows of a CSV file whose fields may hold line breaks and doubled quotes.
fn rows(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => field.extend(chars.next()),
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut field)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            _ => field.push(c),
        }
    }
    rows
}
