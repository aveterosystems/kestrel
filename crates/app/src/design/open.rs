//! Reading a design from its files.

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::SystemTime,
};

use ecad_kicad::{LoadedBoard, LoadedSchematic, ProjectRules};
use ecad_model::{Board, Schematic};
use ecad_render::{Scene, SheetStyle, three::Library};

use crate::{
    PROJECT_ENDING,
    design::{
        Design,
        board_file::{BoardFile, Stamp},
        demands::Demands,
        project_file, rules_file,
        schematic_file::SchematicFile,
        setup_file,
        sheet_files::SheetFiles,
    },
    editing::RecoveryCopy,
    settings,
};

/// Reads a KiCad project from any one of its files, with those of them from a recovery copy that it has. This is the one place files come in: it runs off the interface thread, and an error is shown to the user as
/// it stands.
pub(crate) fn open_with(path: &Path, copy: Option<&RecoveryCopy>, sheet_style: SheetStyle) -> Result<Design, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if !path.exists() {
        return Err(format!("{name} no longer exists."));
    }
    let kind = path.extension().unwrap_or_default().to_string_lossy();
    if !["kicad_pro", "kicad_pcb", "kicad_sch"].contains(&&*kind) {
        return Err(format!("{name} isn't a KiCad project, board or schematic."));
    }
    // Taken before it is read, so that a change made meanwhile is noticed when it is saved.
    let board_path = path.with_extension("kicad_pcb");
    let since = SystemTime::now();
    let copies = |kind| copy.map_or(vec![], |copy| copy.copies(kind));
    let (board_copy, sheet_copies) = (copies("kicad_pcb").pop(), copies("kicad_sch"));
    let kept_stamp = |path: &Path| copy.map(|copy| copy.about.files.iter().find(|file| file.path == *path)?.stamp);
    let stamp = match &board_copy {
        Some((path, _)) => kept_stamp(path).flatten(),
        None => Stamp::of(&board_path),
    };
    let (board, schematic) = read_both(path, board_copy.as_ref().map(|c| &*c.1), &sheet_copies)
        .ok_or(format!("Couldn't read the schematic of {name}."))?;
    let mut notes = vec![];
    // The file that was asked for has to open. The one beside it may fail.
    let must_open = kind == "kicad_pcb" || schematic.is_none();
    let mut board = part("board", board, must_open, &mut notes)?;
    if let Some(loaded) = &mut board {
        let copy = copies(PROJECT_ENDING).pop().map(|(_, copy)| copy);
        let read = project_file::read_into(&mut loaded.board, &copy.unwrap_or(project_file::beside(path)));
        notes.extend(read.err());
    }
    let must_open = kind == "kicad_sch" || board.is_none();
    let mut schematic = part("schematic", schematic, must_open, &mut notes)?;
    if board.is_none() && schematic.is_none() {
        return Err(format!("No board or schematic next to {name}."));
    }
    note_repairs(board.as_ref(), schematic.as_ref(), &mut notes);

    let demands = Demands::read(path, board.as_ref(), schematic.as_ref(), &notes);
    let settings = demands.board.clone().unwrap_or_default();
    if let Some(loaded) = &mut board {
        let copy = copies(rules_file::ENDING).pop();
        let copy = copy.and_then(|(_, copy)| rules_file::text_of(&copy).ok().flatten());
        loaded.board.custom_rules = copy.or(settings.custom_rules.clone());
        loaded.board.check_settings = Some(Arc::new(match copies("kicad_pro").pop() {
            Some((_, copy)) => loaded.check_settings_in(&copy),
            None => settings.checks.clone(),
        }));
    }
    let models = board.as_ref().map(LoadedBoard::models).unwrap_or_default();
    let mut restored: BTreeSet<PathBuf> = sheet_copies.into_iter().map(|(path, _)| path).collect();
    let sheet_files = schematic.as_ref().map(|loaded| {
        let kept = restored.iter().map(|path| (path.clone(), kept_stamp(path).flatten()));
        SheetFiles::of(loaded, since).with(kept.collect())
    });
    let mut from_copy = None;
    if let (Some(loaded), Some((project, copy))) = (&mut schematic, copies("kicad_pro").pop()) {
        let old = (loaded.schematic.check_settings.clone(), loaded.schematic.wire_hops);
        let copied = (
            Arc::new(loaded.check_settings_in(&copy)),
            ecad_kicad::load_wire_hops(&copy),
        );
        from_copy = Some(copied).filter(|now| *now != old);
        // It may be all that was changed of the schematic.
        restored.extend(from_copy.is_some().then_some(project));
    }
    let without_board = || Board {
        net_settings: ProjectRules::read(&path.with_extension("kicad_pro")).nets,
        ..Board::default()
    };
    let mut design = Design::styled(
        board
            .as_ref()
            .map_or_else(without_board, |b| match copies("kicad_pro").pop() {
                Some((_, copy)) => with_rules_of(b.board.clone(), &copy),
                None => b.board.clone(),
            }),
        schematic.as_ref().map(|s| s.schematic.clone()).unwrap_or_default(),
        sheet_style,
    );
    if let Some((check_settings, wire_hops)) = from_copy {
        let schematic = (*design.schematic).clone();
        design.schematic = Arc::new(Schematic {
            check_settings,
            wire_hops,
            ..schematic
        });
    }
    if let Some(loaded) = schematic.as_ref().filter(|_| design.board.variants.list.is_empty()) {
        design.board.variants.list = Arc::new(loaded.variants.clone());
    }
    design.demands = Arc::new(demands);
    design.sheet_files = Arc::new(sheet_files.unwrap_or_default());
    let repairs = copy.map_or(0, |copy| copy.about.repairs);
    design.schematic_file = schematic.map(|loaded| {
        let mut file = SchematicFile::new(loaded, restored);
        file.repairs += repairs;
        Arc::new(file)
    });
    design.file = board.zip(stamp).map(|(board, stamp)| {
        let mut file = BoardFile::new(board_path, board, stamp, &settings);
        if board_copy.is_some() {
            (file.is_restored, file.repairs) = (true, repairs);
            file.has_old_areas = copy.is_some_and(|copy| copy.about.has_old_areas);
        }
        Arc::new(file)
    });
    let copy = copies(setup_file::ENDING).pop().map(|(_, copy)| copy);
    read_setup(path, copy.as_deref(), &mut design, &mut notes);
    design.library = library(path, models);
    design.name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    design.note = (!notes.is_empty()).then(|| notes.join(" "));
    Ok(design)
}

/// Only the board of a project, to look at in 3D: what there is to draw, and where its models are.
pub(crate) fn board_alone(path: &Path) -> Result<(Arc<Scene>, Library), String> {
    let path = path.with_extension("kicad_pcb");
    let loaded = ecad_kicad::load_board_copy(&path, &path).map_err(|e| e.to_string())?;
    let library = library(&path, loaded.models());
    Ok((Arc::new(Scene::build(&loaded.board)), library))
}

/// The models for the board of a project, of which `inside` are in its file.
fn library(path: &Path, inside: HashMap<Arc<str>, Arc<[u8]>>) -> Library {
    Library {
        project: path.parent().unwrap_or(Path::new("")).to_owned(),
        inside,
        cache: settings::cache("models"),
        ..Default::default()
    }
}

/// The board with the net classes, colours and limits of a recovery copy.
fn with_rules_of(mut board: Board, copy: &Path) -> Board {
    let mut rules = ProjectRules::read(copy);
    Arc::make_mut(&mut rules.nets).number_like(&board.net_settings);
    board.net_settings = rules.nets;
    board.limits = Arc::new(board.limits.with(&rules.limits));
    board.settle_classes();
    board
}

/// The same without a recovery copy.
#[cfg(test)]
pub(crate) fn open_design(path: &Path) -> Result<Design, String> {
    open_with(path, None, SheetStyle::default())
}

/// A file that was read, one that failed, or none if it is not there.
type Read<T> = Option<Result<T, ecad_kicad::Error>>;

/// Reads the board and the schematic at the same time. Nothing comes back if reading the schematic hit a fault.
fn read_both(
    path: &Path,
    board_copy: Option<&Path>,
    sheet_copies: &[(PathBuf, PathBuf)],
) -> Option<(Read<LoadedBoard>, Read<LoadedSchematic>)> {
    let beside = |kind: &str| Some(path.with_extension(kind)).filter(|p| p.exists());
    thread::scope(|scope| {
        let schematic = scope.spawn(|| beside("kicad_sch").map(|p| ecad_kicad::load_schematic_copy(&p, sheet_copies)));
        let board = beside("kicad_pcb").map(|p| ecad_kicad::load_board_copy(board_copy.unwrap_or(&p), &p));
        Some((board, schematic.join().ok()?))
    })
}

/// What was read. A failure is an error if this part has to open, else a note.
fn part<T>(what: &str, read: Read<T>, must_open: bool, notes: &mut Vec<String>) -> Result<Option<T>, String> {
    match read {
        Some(Err(e)) if must_open => Err(e.to_string()),
        Some(Err(e)) => {
            notes.push(format!("Couldn't read the {what}. {e}"));
            Ok(None)
        }
        read => Ok(read.and_then(Result::ok)),
    }
}

/// Says what was damaged, and what may be missing.
fn note_repairs(board: Option<&LoadedBoard>, schematic: Option<&LoadedSchematic>, notes: &mut Vec<String>) {
    let boards = board.iter().map(|b| (&b.tree, ecad_kicad::BOARD_VERSION));
    let sheets = schematic.iter().flat_map(|s| &s.files);
    let sheets = sheets.map(|f| (&f.tree, ecad_kicad::SCHEMATIC_VERSION));
    let (mut repairs, mut newer) = (0, false);
    for (tree, known) in boards.chain(sheets) {
        repairs += tree.repairs().len();
        newer |= tree.version() > known;
    }
    if repairs > 0 {
        let places = if repairs == 1 { "place" } else { "places" };
        notes.push(format!(
            "Repaired {repairs} damaged {places} to open it. The file on disk wasn't changed."
        ));
    }
    if newer {
        notes.push("Made by a newer version of KiCad. Some content may be missing.".into());
    }
}

/// Reads the simulation setup that is kept beside the project, with the loads of a recovery copy if it has them.
fn read_setup(path: &Path, copy: Option<&Path>, design: &mut Design, notes: &mut Vec<String>) {
    let file = setup_file::beside(path);
    let setup = setup_file::read(&file).map(|mut setup| {
        if let Some(Ok(copy)) = copy.map(setup_file::read) {
            setup.set_loads(copy.loads());
        }
        setup
    });
    match setup {
        Ok(setup) => {
            design.set_up(setup);
            design.setup_file = Some(file);
        }
        Err(e) => notes.push(format!("{e} The file wasn't changed, and new changes won't be saved.")),
    }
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
