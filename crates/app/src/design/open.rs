//! Reading a design from its files.

use std::{path::Path, thread};

use ecad_render::three::Library;
use ecad_sim::Setup;

use crate::design::Design;

/// Reads a KiCad project from any one of its files. This is the one place files come in: it runs off
/// the interface thread, and an error is shown to the user as it stands.
pub fn open_design(path: &Path) -> Result<Design, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if !path.exists() {
        return Err(format!("{name} is not there any more."));
    }
    let kind = path.extension().unwrap_or_default().to_string_lossy();
    if !["kicad_pro", "kicad_pcb", "kicad_sch"].contains(&&*kind) {
        return Err(format!("{name} is not a KiCad project, board or schematic."));
    }
    let beside = |kind: &str| Some(path.with_extension(kind)).filter(|p| p.exists());
    let (board, sheets) = thread::scope(|s| {
        let sheets = s.spawn(|| beside("kicad_sch").map(|p| ecad_kicad::load_schematic(&p)));
        let board = beside("kicad_pcb").map(|p| ecad_kicad::load_board(&p));
        (board, sheets.join())
    });
    let Ok(sheets) = sheets else {
        return Err(format!("The schematic of {name} could not be read."));
    };
    let mut notes = vec![];
    let (mut repairs, mut newer) = (0, false);
    // The file that was asked for has to open. The one beside it may fail.
    let mut part = |asked: bool, what: &str, e: ecad_kicad::Error| {
        if asked {
            return Err(e.to_string());
        }
        notes.push(format!("The {what} could not be read. {e}"));
        Ok(())
    };
    let mut models = Default::default();
    let board = match board {
        Some(Ok(b)) => {
            repairs += b.tree.repairs().len();
            newer |= b.tree.version() > ecad_kicad::BOARD_VERSION;
            models = b.models();
            Some(b.board)
        }
        Some(Err(e)) => part(kind == "kicad_pcb" || sheets.is_none(), "board", e).map(|()| None)?,
        None => None,
    };
    let schematic = match sheets {
        Some(Ok(s)) => {
            repairs += s.files.iter().map(|f| f.tree.repairs().len()).sum::<usize>();
            newer |= s.files.iter().any(|f| f.tree.version() > ecad_kicad::SCHEMATIC_VERSION);
            Some(s.schematic)
        }
        Some(Err(e)) => part(kind == "kicad_sch" || board.is_none(), "schematic", e).map(|()| None)?,
        None => None,
    };
    if board.is_none() && schematic.is_none() {
        return Err(format!("There is no board or schematic beside {name}."));
    }
    if repairs > 0 {
        let places = if repairs == 1 { "place" } else { "places" };
        notes.push(format!(
            "Damaged in {repairs} {places}, which were put right to show it. The file is as it was."
        ));
    }
    if newer {
        notes.push("Made by a newer KiCad, so some of it may be missing here.".into());
    }
    let setup_file = path.with_extension("simulation.json");
    let setup = match std::fs::read_to_string(&setup_file) {
        Ok(text) => Setup::from_json(&text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("The simulation setup cannot be read: {e}.")),
    };
    let kept = setup.is_ok();
    let setup = setup.unwrap_or_else(|e| {
        notes.push(format!(
            "{e} Its file is left as it is, and changes to the setup are not kept."
        ));
        None
    });
    let mut design = Design::new(board.unwrap_or_default(), schematic.unwrap_or_default());
    design.setup = setup.unwrap_or_default();
    design.setup_file = kept.then_some(setup_file);
    design.library = Library {
        project: path.parent().unwrap_or(Path::new("")).to_owned(),
        inside: models,
        cache: crate::settings::cache(),
        ..Default::default()
    };
    design.name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    design.note = (!notes.is_empty()).then(|| notes.join(" "));
    Ok(design)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens KiCad's own demos the way the app does. They come from `scripts/corpus.sh`.
    #[test]
    #[ignore]
    fn kicads_demos_open_from_any_of_their_files() {
        let home = std::env::var("HOME").unwrap();
        let root = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
        let demos = std::path::Path::new(&root).join("kicad/demos");
        let feather = demos.join("royalblue54L_feather/RoyalBlue54L-Feather.kicad_sch");
        for kind in ["kicad_pro", "kicad_pcb", "kicad_sch"] {
            let start = std::time::Instant::now();
            let d = open_design(&feather.with_extension(kind)).unwrap();
            println!("{kind} in {:.0} ms", start.elapsed().as_secs_f64() * 1000.);
            assert_eq!(d.name, "RoyalBlue54L-Feather");
            assert!(!d.facts.part_list.is_empty() && !d.schematic.instances.is_empty());
            assert_eq!(d.note, None);
        }
        // The schematic alone has the parts and nets of the board, whose nets go by the same names.
        let full = open_design(&feather).unwrap();
        let alone = crate::design::Design::new(ecad_model::Board::default(), full.schematic.clone());
        let names = |d: &crate::design::Design| -> std::collections::BTreeSet<String> {
            d.facts
                .net_list
                .iter()
                .map(|n| d.board.nets[n.0 as usize].name.to_string())
                .collect()
        };
        assert_eq!(names(&alone), names(&full));
        println!(
            "{} parts on the schematic, {} on the board",
            alone.facts.part_list.len(),
            full.facts.part_list.len()
        );
        // One with its end cut off still opens, and says so.
        let cut = std::env::temp_dir().join(format!("ecad-cut-{}.kicad_pcb", std::process::id()));
        let text = std::fs::read(feather.with_extension("kicad_pcb")).unwrap();
        std::fs::write(&cut, &text[..text.len() / 2]).unwrap();
        let d = open_design(&cut);
        std::fs::remove_file(&cut).unwrap();
        let note = d.unwrap().note.unwrap();
        assert!(note.starts_with("Damaged in "), "{note}");
        for big in ["jetson-agx-thor-baseboard", "vme-wren"] {
            let folder = std::fs::read_dir(demos.join(big)).unwrap();
            let board = folder
                .filter_map(|f| Some(f.ok()?.path()))
                .find(|p| p.extension().is_some_and(|e| e == "kicad_pcb"))
                .unwrap();
            let start = std::time::Instant::now();
            let d = open_design(&board).unwrap();
            println!(
                "{big} in {:.0} ms, {} tracks, {} sheets",
                start.elapsed().as_secs_f64() * 1000.,
                d.board.tracks.len(),
                d.sheets.len()
            );
        }
        let missing = demos.join("royalblue54L_feather/nothing.kicad_pcb");
        assert!(open_design(&missing).is_err());
        assert!(open_design(&demos.join("CMakeLists.txt")).is_err());
    }
}
