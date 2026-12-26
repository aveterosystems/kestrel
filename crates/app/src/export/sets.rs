//! Output sets: the choices of the window saved under a name in the project, so that the same files can be made again
//! in one go. Each is a KiCad job set beside the board, so that `kicad-cli jobset run` makes what KiCad has as well,
//! and what KiCad has no place for is kept in the project's own file under the same name.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use ecad_kicad::{Destination, JOBSET_ENDING, Job, Jobset};
use ecad_model::{Board, LayerId};
use serde_json::{Map, Value, json};

use super::{
    Choices,
    choices::{Origin, is_needed},
};
use crate::design::project_file::{self, write_whole};

/// Where the project's own file keeps the sets.
const KEY: &str = "output_sets";

/// A set as it is saved.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OutputSet {
    pub choices: Choices,
    pub destination: Destination,
}

/// The names of the sets in a project's folder, sorted.
pub(super) fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let is_set = |path: &Path| path.extension().is_some_and(|e| e == JOBSET_ENDING);
    let paths = entries.map(|entry| entry.path()).filter(|path| is_set(path));
    let mut names: Vec<String> = paths
        .filter_map(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// Why a name cannot be that of a set, in words for the user.
pub(super) fn refusal(name: &str) -> Option<String> {
    let is_bad = name.starts_with('.') || name.chars().any(|c| "/\\:*?\"<>|".contains(c) || c.is_control());
    is_bad.then(|| format!("A set cannot be called {name}, as that is not a name for a file."))
}

/// Reads a set. What the project's own file does not say comes from `usual`.
pub(super) fn read(board: &Path, name: &str, usual: &Choices) -> Result<OutputSet, String> {
    let path = jobset_path(board, name);
    let text = fs::read_to_string(&path).map_err(|e| format!("The set {name} cannot be read: {e}."))?;
    let jobset = Jobset::parse(&text).map_err(|why| format!("The set {name} cannot be read, as {why}."))?;
    let own = project_file::part(&project_file::beside(board), KEY)?;
    let kept = own.as_ref().and_then(|all| all.get(name)).cloned();
    let mut choices: Choices = kept
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_else(|| usual.clone());
    choices.places = usual.places.clone();
    with_jobs(&mut choices, &jobset.jobs());
    let destination = jobset.destination().unwrap_or_else(|| usual_destination(name));
    choices.zip = destination.is_zip;
    Ok(OutputSet { choices, destination })
}

/// Saves a set, keeping whatever else its job set has.
pub(super) fn write(board_file: &Path, board: &Board, name: &str, set: &OutputSet) -> Result<(), String> {
    let path = jobset_path(board_file, name);
    let mut jobset = match fs::read_to_string(&path) {
        Ok(text) => Jobset::parse(&text).map_err(|why| format!("The set {name} is left as it is, as {why}."))?,
        Err(e) if e.kind() == ErrorKind::NotFound => Jobset::default(),
        Err(e) => return Err(format!("The set {name} cannot be read: {e}.")),
    };
    jobset.set_jobs(&jobs_of(&set.choices), |job| settings(job, &set.choices, board));
    jobset.set_destination(&set.destination);
    let mut kept = serde_json::to_value(&set.choices).map_err(|e| e.to_string())?;
    if let Some(all) = kept.as_object_mut() {
        all.remove("places");
    }
    let own = project_file::beside(board_file);
    project_file::change_part(&own, KEY, |all| {
        all.insert(name.to_owned(), kept);
    })?;
    write_whole(jobset.text().as_bytes(), &path).map_err(|e| format!("The set {name} could not be saved: {e}."))
}

/// Deletes a set and what the project's own file keeps of it.
pub(super) fn delete(board: &Path, name: &str) -> Result<(), String> {
    project_file::change_part(&project_file::beside(board), KEY, |all| {
        all.remove(name);
    })?;
    match fs::remove_file(jobset_path(board, name)) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(format!("The set {name} could not be deleted: {e}.")),
        _ => Ok(()),
    }
}

/// Where the files of a set go, with the project's name in place of `${PROJECTNAME}`.
pub(super) fn resolve(board: &Path, destination: &Destination) -> PathBuf {
    let project = board.file_stem().unwrap_or_default().to_string_lossy();
    let path = destination.path.replace("${PROJECTNAME}", &project);
    board.parent().unwrap_or(Path::new("")).join(path)
}

/// A place as a set keeps it: relative to the project's folder when it is inside.
pub(super) fn destination_of(board: &Path, place: &Path, is_zip: bool) -> Destination {
    let folder = board.parent().unwrap_or(Path::new(""));
    let path = place.strip_prefix(folder).unwrap_or(place);
    Destination {
        is_zip,
        path: path.to_string_lossy().into_owned(),
    }
}

/// Where a new set's files go.
fn usual_destination(name: &str) -> Destination {
    Destination {
        is_zip: false,
        path: format!("outputs/{name}"),
    }
}

fn jobset_path(board: &Path, name: &str) -> PathBuf {
    board.with_file_name(format!("{name}.{JOBSET_ENDING}"))
}

/// The jobs that make what the choices ask for.
fn jobs_of(choices: &Choices) -> Vec<Job> {
    let asked = [
        (choices.check_first, Job::BoardCheck),
        (choices.check_first, Job::SchematicCheck),
        (choices.board, Job::Gerbers),
        (choices.board, Job::Drill),
        (choices.positions, Job::Positions),
        (choices.parts, Job::PartsList),
        (choices.schematic_pdf, Job::SchematicPdf),
        (choices.board_pdf, Job::BoardPdf),
        (choices.ipc2581, Job::Ipc2581),
        (choices.odb, Job::Odb),
        (choices.test_netlist, Job::TestNetlist),
        (choices.step, Job::Step),
    ];
    asked.into_iter().filter(|(on, _)| *on).map(|(_, job)| job).collect()
}

/// Which files the choices ask for, from the jobs of a set, which KiCad may have changed.
fn with_jobs(choices: &mut Choices, jobs: &[Job]) {
    let has = |job| jobs.contains(&job);
    choices.check_first = has(Job::BoardCheck) || has(Job::SchematicCheck);
    choices.board = has(Job::Gerbers) || has(Job::Drill);
    choices.positions = has(Job::Positions);
    choices.parts = has(Job::PartsList);
    choices.schematic_pdf = has(Job::SchematicPdf);
    choices.board_pdf = has(Job::BoardPdf);
    choices.ipc2581 = has(Job::Ipc2581);
    choices.odb = has(Job::Odb);
    choices.test_netlist = has(Job::TestNetlist);
    choices.step = has(Job::Step);
}

/// What KiCad needs to be told of the choices for one job.
fn settings(job: Job, choices: &Choices, board: &Board) -> Map<String, Value> {
    let of_board = choices.origin == Origin::OfBoard;
    let layers = || {
        let ids = (0..board.layers.len().min(128)).map(|i| LayerId(i as u8));
        let chosen = ids.filter(|&id| {
            let layer = &board.layers[usize::from(id.0)];
            is_needed(layer) || choices.drawings.contains(&*layer.name)
        });
        let names: Vec<String> = chosen
            .map(|id| board.layers[usize::from(id.0)].name.to_string())
            .collect();
        json!(names)
    };
    let settings = match job {
        Job::Gerbers => json!({
            "layers": layers(),
            "use_drill_origin": of_board,
            "subtract_solder_mask_from_silk": choices.cut_silk,
        }),
        Job::Drill => json!({ "drill_origin": if of_board { "plot" } else { "abs" } }),
        Job::Positions => json!({ "use_drill_place_file_origin": of_board }),
        Job::BoardPdf => json!({ "layers": layers(), "black_and_white": !choices.pdf_in_colour }),
        Job::SchematicPdf => json!({ "black_and_white": !choices.pdf_in_colour, "plot_all": true }),
        Job::Step => json!({
            "use_drill_origin": of_board,
            "export_components": choices.step_parts,
            "export_tracks": choices.step_copper,
            "export_pads": choices.step_copper,
            "export_zones": choices.step_copper,
            "export_silkscreen": choices.step_silk,
        }),
        _ => json!({}),
    };
    settings.as_object().cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_asked_for_come_back_from_the_jobs() {
        let choices = Choices {
            check_first: true,
            board: true,
            positions: false,
            parts: false,
            ipc2581: true,
            test_netlist: true,
            step: true,
            ..Choices::default()
        };
        let mut read = Choices {
            positions: true,
            ..Choices::default()
        };
        with_jobs(&mut read, &jobs_of(&choices));
        assert_eq!(read, choices);
    }

    #[test]
    fn names_that_are_not_file_names_are_refused() {
        assert!(refusal("Fab for JLC").is_none());
        for bad in ["a/b", ".hidden", "x:y", "tab\t"] {
            assert!(refusal(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn places_inside_the_project_are_kept_relative_to_it() {
        let board = Path::new("/p/amp.kicad_pcb");
        let inside = destination_of(board, Path::new("/p/outputs/fab"), false);
        assert_eq!(inside.path, "outputs/fab");
        assert_eq!(resolve(board, &inside), Path::new("/p/outputs/fab"));
        let outside = destination_of(board, Path::new("/q/fab.zip"), true);
        assert_eq!(resolve(board, &outside), Path::new("/q/fab.zip"));
        let named = Destination {
            is_zip: true,
            path: "out/${PROJECTNAME}.zip".to_owned(),
        };
        assert_eq!(resolve(board, &named), Path::new("/p/out/amp.zip"));
    }
}
