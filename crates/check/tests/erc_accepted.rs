//! Whether KiCad takes the findings of a schematic that are accepted here, by the words they get in the project file.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_check::erc::check;
use ecad_kicad::{load_erc_settings, load_libraries, load_schematic, name_sheet_exclusions};
use ecad_model::{CheckSettings, Severity};
use ecad_nets::Nets;

#[path = "../../kicad/tests/common/mod.rs"]
mod common;
mod truth;
use common::{corpus, files};
use truth::{PARTS, electrical_accepting, folders};

/// How many of a kind are found here, how many of those KiCad has as accepted, and how many it has in all.
#[derive(Debug, Default)]
struct Row {
    ours: usize,
    taken: usize,
    theirs: usize,
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn kicad_takes_what_is_accepted_here() {
    let mut table: BTreeMap<String, Row> = BTreeMap::new();
    let projects = files(&PARTS.map(|part| corpus().join(part)), |name| {
        name.ends_with(".kicad_pro")
    });
    for path in projects.iter().map(|project| project.with_extension("kicad_sch")) {
        let (Ok(mut loaded), Ok(settings)) = (load_schematic(&path), load_erc_settings(&path)) else {
            continue;
        };
        let nets = Nets::build(&loaded.schematic);
        let libraries = load_libraries(&path, &loaded.schematic, &folders());
        let found = check(&loaded.schematic, &nets, &settings, Some(&libraries), None);
        let exclusions = found
            .iter()
            .map(|finding| finding.exclusion(&loaded.schematic))
            .collect();
        let checks = CheckSettings {
            severities: loaded.schematic.check_settings.severities.clone(),
            exclusions,
        };
        loaded.schematic.check_settings = Arc::new(checks);
        let named = name_sheet_exclusions(&loaded, &loaded.schematic, &[]).unwrap();
        let texts: Vec<&str> = named.exclusions.iter().filter_map(|e| e.written.as_deref()).collect();
        let Some(report) = electrical_accepting(&path, &texts) else {
            println!("no answer for {}", path.display());
            continue;
        };
        // Ours takes them all, whatever KiCad does.
        let again = check(&loaded.schematic, &nets, &settings, Some(&libraries), None);
        assert!(
            again.iter().all(|f| f.severity == Severity::Excluded),
            "{}",
            path.display()
        );
        for finding in &found {
            table.entry(finding.kind.key().to_owned()).or_default().ours += 1;
        }
        let list = |value: &serde_json::Value| value.as_array().cloned().unwrap_or_default();
        for one in list(&report["sheets"])
            .iter()
            .flat_map(|sheet| list(&sheet["violations"]))
        {
            let kind = one["type"].as_str().unwrap_or_default().to_owned();
            let is_taken = one["excluded"].as_bool() == Some(true);
            if !is_taken && std::env::var("SHOW").is_ok_and(|show| show == kind) {
                println!("{}: {one}", path.display());
                texts
                    .iter()
                    .filter(|text| text.starts_with(&kind))
                    .take(3)
                    .for_each(|text| println!("   {text}"));
            }
            let row = table.entry(kind).or_default();
            row.theirs += 1;
            row.taken += usize::from(is_taken);
        }
    }
    for (kind, row) in &table {
        println!("{kind:28}{:>8}{:>8}{:>8}", row.ours, row.taken, row.theirs);
    }
    assert!(!table.is_empty());
}
