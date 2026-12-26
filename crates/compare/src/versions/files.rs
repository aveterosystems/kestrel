//! Which files of a folder belong to a project. A repository often holds more: firmware, documents, other projects.

use std::collections::BTreeSet;
use std::path::Path;

/// Files that go by the name of their project.
const NAMED: [&str; 5] = ["kicad_pro", "kicad_pcb", "kicad_dru", "kestrel", "simulation.json"];

/// Files that belong to it whatever they are called: sheets, its own libraries, page layouts and output sets.
const KINDS: [&str; 8] = [
    "kicad_sch",
    "kicad_sym",
    "kicad_mod",
    "kicad_wks",
    "kicad_jobset",
    "step",
    "stp",
    "wrl",
];

const TABLES: [&str; 3] = ["fp-lib-table", "sym-lib-table", "design-block-lib-table"];

/// The same as patterns for git, for the commits that are about a project at all.
pub(super) fn patterns() -> Vec<String> {
    let ends = NAMED.iter().chain(&KINDS).map(|end| format!(":(icase)*.{end}"));
    ends.chain(TABLES.iter().map(|table| format!("*{table}"))).collect()
}

/// Those of the files that belong to the project `name`, each given from the project's folder on.
pub(super) fn of_project(name: &str, files: impl IntoIterator<Item = String>) -> BTreeSet<String> {
    let files: BTreeSet<String> = files.into_iter().collect();
    let projects = files.iter().filter_map(|file| file.strip_suffix(".kicad_pro"));
    let others: Vec<&str> = projects.filter(|project| *project != name).collect();
    let folders: Vec<String> = others
        .iter()
        .filter_map(|project| Some(format!("{}/", project.rsplit_once('/')?.0)))
        .collect();
    let is_of_other =
        |file: &str| folders.iter().any(|folder| file.starts_with(folder)) || others.contains(&stem(file));
    let own = files.iter().filter(|file| belongs(name, file) && !is_of_other(file));
    own.cloned().collect()
}

fn belongs(name: &str, file: &str) -> bool {
    if file.split('/').any(stays_out) {
        return false;
    }
    let is_named = file.strip_prefix(name).and_then(|rest| rest.strip_prefix('.'));
    let last = file.rsplit('/').next().unwrap_or(file);
    // Makers send their models with either .step or .STEP.
    let kind = Path::new(last)
        .extension()
        .and_then(|kind| kind.to_str())
        .unwrap_or("")
        .to_lowercase();
    is_named.is_some_and(|end| NAMED.contains(&end)) || KINDS.contains(&&*kind) || TABLES.contains(&last)
}

/// Hidden files, locks, and copies that KiCad keeps.
fn stays_out(part: &str) -> bool {
    part.starts_with(['.', '~', '#']) || part.starts_with("_autosave-") || part.ends_with("-backups")
}

/// A sheet without its ending, as the top one goes by the name of its project.
fn stem(file: &str) -> &str {
    file.strip_suffix(".kicad_sch").unwrap_or("")
}
