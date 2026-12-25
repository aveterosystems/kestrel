//! What the job file says of the board and of each file.

use serde_json::Value;

use crate::exports::{self, Export};

#[test]
#[ignore = "needs KiCad and its demo boards"]
fn job_files_say_the_same() {
    let (mut boards, mut wrong) = (0, vec![]);
    for export in exports::all() {
        let Ok(loaded) = ecad_kicad::load_board(&export.board()) else {
            continue;
        };
        let Ok(theirs) = std::fs::read_to_string(export.folder.join("gerbers/board-job.gbrjob")) else {
            continue;
        };
        let theirs: Value = serde_json::from_str(&theirs).unwrap();
        let set = exports::ours(&export, &loaded.board, &exports::options());
        let ours = set.files.iter().find(|f| f.name.ends_with(".gbrjob")).unwrap();
        let ours: Value = serde_json::from_str(ours.text()).unwrap();
        boards += 1;
        let mut said = general(&export, &ours, &theirs);
        said.extend(rules(&export, &ours, &theirs));
        said.extend(files(&ours, &theirs));
        said.extend(sheets(&export, &ours, &theirs));
        wrong.extend(said.into_iter().map(|s| format!("{} {s}", export.name)));
    }
    println!("{boards} boards");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn general(export: &Export, ours: &Value, theirs: &Value) -> Vec<String> {
    let (ours, theirs) = (&ours["GeneralSpecs"], &theirs["GeneralSpecs"]);
    let mut out = vec![];
    for what in ["LayerNumber", "BoardThickness", "Finish"] {
        // KiCad writes its usual board where the file says nothing.
        if !same(&ours[what], &theirs[what]) && !ours[what].is_null() {
            out.push(format!("{what}: {} {}", ours[what], theirs[what]));
        }
    }
    for what in [
        "ImpedanceControlled",
        "Castellated",
        "Press-fit",
        "EdgePlating",
        "EdgeConnector",
    ] {
        if ours[what] != theirs[what] {
            out.push(format!("{what}: {} {}", ours[what], theirs[what]));
        }
    }
    for side in ["X", "Y"] {
        let (a, b) = (&ours["Size"][side], &theirs["Size"][side]);
        // KiCad adds the width of the line that draws the edge.
        let wider = a.as_f64().zip(b.as_f64()).map(|(a, b)| b - a);
        // Its edge has a drill target, which reaches outside and which KiCad does not count.
        let odd = export.name.contains("issue7567");
        if wider.is_some_and(|w| !(-0.001..0.5).contains(&w)) && !odd {
            out.push(format!("size: {a} {b}"));
        }
    }
    out
}

fn rules(export: &Export, ours: &Value, theirs: &Value) -> Vec<String> {
    // Without a project KiCad takes 0.2 mm as the clearance of all nets.
    let has_project = export.board().with_extension("kicad_pro").exists();
    let mut out = vec![];
    for (ours, theirs) in list(ours, "DesignRules").iter().zip(list(theirs, "DesignRules")) {
        for (rule, a) in ours.as_object().into_iter().flatten() {
            let b = &theirs[rule];
            let skipped = match rule.as_str() {
                "MinLineWidth" => false,
                // KiCad counts what a pad asks for on its mask as if that were an inner layer.
                "PadToPad" | "PadToTrack" => true,
                // It writes 0 where a setting of the board takes over, or leaves the board's least gap out.
                "TrackToTrack" => !has_project || a.as_f64() > b.as_f64(),
                _ => !has_project,
            };
            if !skipped && !same(a, b) {
                out.push(format!("{} {rule}: {a} {b}", ours["Layers"]));
            }
        }
    }
    out
}

/// KiCad lists only files that a board maker needs, so those it lacks are passed over.
fn files(ours: &Value, theirs: &Value) -> Vec<String> {
    let mut out = vec![];
    for file in list(ours, "FilesAttributes") {
        let mut others = list(theirs, "FilesAttributes").iter();
        let other = others.find(|f| f["FileFunction"] == file["FileFunction"]);
        if let Some(other) = other.filter(|f| f["FilePolarity"] != file["FilePolarity"]) {
            out.push(format!("{file} {other}"));
        }
    }
    out
}

fn sheets(export: &Export, ours: &Value, theirs: &Value) -> Vec<String> {
    // Made-up or damaged stacks, which KiCad swaps for its own.
    if ["ipc2581", "Stackup", "zone_filler"]
        .iter()
        .any(|n| export.name.contains(n))
    {
        return vec![];
    }
    let pairs = list(ours, "MaterialStackup")
        .iter()
        .zip(list(theirs, "MaterialStackup"));
    let differ = |(a, b): &(&Value, &Value)| a["Type"] != b["Type"] || !same(&a["Thickness"], &b["Thickness"]);
    pairs.filter(differ).map(|(a, b)| format!("{a} {b}")).collect()
}

fn list<'a>(job: &'a Value, name: &str) -> &'a [Value] {
    job[name].as_array().map_or(&[], Vec::as_slice)
}

/// KiCad rounds to a ten-thousandth of a millimetre.
fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-4,
        _ => a == b,
    }
}
