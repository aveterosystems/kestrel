//! Changes to the layer stack, saved and read again.

mod common;

use std::sync::Arc;

use common::*;
use ecad_edit::*;
use ecad_kicad::LoadedBoard;
use ecad_model::*;

fn read(name: &str, text: &str) -> LoadedBoard {
    let folder = Folder::new(name);
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, text).unwrap();
    load(&path)
}

/// The board of a project that was just made, which has two layers and no stack.
/// A new board as KiCad makes it, which says nothing of its stack.
fn bare_board() -> LoadedBoard {
    let folder = Folder::new("new-stack");
    let project = ecad_kicad::new_project(&folder.0.join("one")).unwrap();
    let board = project.with_extension("kicad_pcb");
    let text = std::fs::read_to_string(&board).unwrap();
    let (before, rest) = text.split_once("\n\t\t(stackup").unwrap();
    let (_, after) = rest.split_once("\n\t\t)").unwrap();
    std::fs::write(&board, format!("{before}{after}")).unwrap();
    load(&board)
}

fn sheet(sheet: usize, to: SheetSetting, mirrored: bool) -> Command {
    Command::Stack(StackEdit::Sheet { sheet, to, mirrored })
}

fn assert_same_stack(read: &Board, made: &Board) {
    assert_eq!(read.stackup, made.stackup);
    assert_eq!((read.thickness, &read.layers), (made.thickness, &made.layers));
}

/// Every value that is changed ends up in its own place, and nothing else does.
#[test]
fn a_changed_sheet_changes_only_its_own_words() {
    let text = "(kicad_pcb\n\t(version 20260206)\n\t(general\n\t\t(thickness 1.6)\n\t)\n\t(layers\n\t\t(0 \"F.Cu\" \
                signal \"Top\")\n\t\t(2 \"B.Cu\" signal)\n\t)\n\t(setup\n\t\t(stackup\n\t\t\t(layer \"F.Cu\"\n\t\t\t\t(type \
                \"copper\")\n\t\t\t\t(thickness 0.035)\n\t\t\t)\n\t\t\t(layer \"dielectric 1\"\n\t\t\t\t(type \
                \"core\")\n\t\t\t\t(thickness 1 locked)\n\t\t\t\t(material \"FR4\")\n\t\t\t\t(epsilon_r \
                4.5)\n\t\t\t\t(loss_tangent 0.02) addsublayer\n\t\t\t\t(thickness 0.53)\n\t\t\t)\n\t\t\t(layer \
                \"B.Cu\"\n\t\t\t\t(type \"copper\")\n\t\t\t\t(thickness 0.035)\n\t\t\t)\n\t\t\t(future_word 7)\n\t\t)\n\t)\n)\n";
    let loaded = read("sheets", text);
    assert_eq!(loaded.board.stackup.len(), 4, "the insulation is of two sheets");
    assert_eq!(written(&loaded, &loaded.board), text);
    let material = SheetSetting::Material {
        name: "RO4350B".into(),
        permittivity: 3.66,
        loss_tangent: 0.0037,
    };
    let commands = [
        sheet(0, SheetSetting::Use(CopperUse::Power), true),
        sheet(1, SheetSetting::Thickness(200_000), false),
        sheet(1, SheetSetting::Prepreg(true), false),
        sheet(2, material, false),
    ];
    let board = edited(&loaded, &commands);
    let new = written(&loaded, &board);
    let expected = text
        .replace("(thickness 1.6)", "(thickness 0.8)")
        .replace("\"F.Cu\" signal", "\"F.Cu\" power")
        .replace("\"core\"", "\"prepreg\"")
        .replace("(thickness 1 locked)", "(thickness 0.2 locked)")
        .replace(
            "(thickness 0.53)",
            "(thickness 0.53)\n\t\t\t\t(material \"RO4350B\")\n\t\t\t\t(epsilon_r 3.66)\n\t\t\t\t(loss_tangent 0.0037)",
        );
    assert_eq!(new, expected);
    assert_same_stack(&read("sheets-again", &new).board, &board);
}

/// KiCad 11 says at what frequency a laminate's figures hold and how they change, and both are kept.
#[test]
fn the_frequency_of_a_laminate_is_read_and_kept() {
    let sheet_text = |extra: &str| {
        format!(
            "(kicad_pcb\n\t(version 20260206)\n\t(general\n\t\t(thickness 1.58)\n\t)\n\t(layers\n\t\t(0 \"F.Cu\" \
             signal)\n\t\t(2 \"B.Cu\" signal)\n\t)\n\t(setup\n\t\t(stackup\n\t\t\t(layer \"F.Cu\"\n\t\t\t\t(type \
             \"copper\")\n\t\t\t\t(thickness 0.035)\n\t\t\t)\n\t\t\t(layer \"dielectric 1\"\n\t\t\t\t(type \
             \"core\")\n\t\t\t\t(thickness 1.51)\n\t\t\t\t(material \"FR4\")\n\t\t\t\t(epsilon_r \
             4.5)\n\t\t\t\t(loss_tangent 0.02){extra}\n\t\t\t)\n\t\t\t(layer \"B.Cu\"\n\t\t\t\t(type \
             \"copper\")\n\t\t\t\t(thickness 0.035)\n\t\t\t)\n\t\t)\n\t)\n)\n"
        )
    };
    // As KiCad 11 writes it (qa/data/pcbnew/issue24875).
    let given = "\n\t\t\t\t(spec_frequency 1000000000)\n\t\t\t\t(dielectric_model constant)";
    let text = sheet_text(given);
    let loaded = read("laminate", &text);
    let core = &loaded.board.stackup[1];
    assert_eq!(
        (core.spec_frequency, core.dielectric_model),
        (Some(1e9), DielectricModel::Constant)
    );
    assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    assert_eq!(written(&loaded, &loaded.board), text);

    let wideband = SheetSetting::DielectricModel(DielectricModel::DjordjevicSarkar);
    let board = edited(
        &loaded,
        &[
            sheet(1, wideband.clone(), false),
            sheet(1, SheetSetting::SpecFrequency(1e7), false),
        ],
    );
    let new = written(&loaded, &board);
    let expected = sheet_text(
        &given
            .replace("1000000000", "10000000")
            .replace("constant", "djordjevic_sarkar"),
    );
    assert_eq!(new, expected);
    assert_same_stack(&read("laminate-again", &new).board, &board);
    let back = SheetSetting::DielectricModel(DielectricModel::Constant);
    assert_eq!(written(&loaded, &edited(&loaded, &[sheet(1, back, false)])), text);

    // A board of KiCad 10 gets the words where KiCad 11 has them.
    let old = read("laminate-old", &sheet_text(""));
    assert_eq!(old.board.stackup[1].spec_frequency, None);
    let new = written(&old, &edited(&old, &[sheet(1, wideband, false)]));
    assert_eq!(new, sheet_text("\n\t\t\t\t(dielectric_model djordjevic_sarkar)"));
    let refused = Command::Stack(StackEdit::Sheet {
        sheet: 1,
        to: SheetSetting::SpecFrequency(1e13),
        mirrored: false,
    });
    assert!(refused.on(&old.board).is_err());
}

/// KiCad has no word for roughness, so its file stays as it was and the project's own file keeps it.
#[test]
fn copper_roughness_is_set_face_by_face_and_not_written_for_kicad() {
    let loaded = bare_board();
    let start = Command::Stack(StackEdit::Start);
    let started = edited(&loaded, std::slice::from_ref(&start));
    let copper = |s: &StackLayer| matches!(s.kind, StackKind::Copper(_));
    let top = started.stackup.iter().position(copper).unwrap();
    let rz = |upper, rz| sheet(top, SheetSetting::Roughness { upper, rz }, true);
    let board = edited(&loaded, &[start.clone(), rz(true, Some(3_048)), rz(false, Some(4_445))]);
    let both = Roughness {
        upper: Some(3_048),
        lower: Some(4_445),
    };
    assert_eq!(board.stackup[top].roughness, both);
    // The bottom layer is upside down, so its faces are the other way round.
    let bottom = opposite(&board.stackup, top).unwrap();
    let flipped = Roughness {
        upper: both.lower,
        lower: both.upper,
    };
    assert_eq!(board.stackup[bottom].roughness, flipped);
    assert_eq!(written(&loaded, &board), written(&loaded, &started));
    // A board whose file has a stack keeps that file as it was.
    let text = written(&loaded, &started);
    let stacked = read("rough-stack", &text);
    let rough = edited(&stacked, &[rz(true, Some(3_048))]);
    assert_eq!(written(&stacked, &rough), text);
    let cleared = edited(&loaded, &[start, rz(true, Some(3_048)), rz(true, None)]);
    assert_eq!(cleared.stackup[top].roughness, Roughness::default());
    assert!(rz(false, Some(30_001)).on(&board).is_err());
    assert!(rz(false, Some(-1)).on(&board).is_err());
    let insulation = SheetSetting::Roughness {
        upper: true,
        rz: Some(1_000),
    };
    assert!(sheet(top + 1, insulation, false).on(&board).is_err());
}

#[test]
fn a_board_without_a_stack_gets_one_in_its_file() {
    let loaded = bare_board();
    assert!(loaded.board.stackup.is_empty());
    let board = edited(&loaded, &[Command::Stack(StackEdit::Start)]);
    let new = written(&loaded, &board);
    assert!(new.contains("(type \"Bottom Solder Mask\")"), "{new}");
    assert_same_stack(&read("started", &new).board, &board);
}

#[test]
fn colours_of_mask_and_printing_are_kept_in_the_file() {
    let loaded = bare_board();
    let paint = |kind, side, colour: Option<&str>| {
        Command::Stack(StackEdit::Colour {
            kind,
            side,
            colour: colour.map(Into::into),
        })
    };
    let commands = [
        Command::Stack(StackEdit::Start),
        paint(LayerKind::Mask, None, Some("Blue")),
        paint(LayerKind::Silk, Some(Side::Top), Some("#FFE838FF")),
    ];
    let board = edited(&loaded, &commands);
    let started = read("coloured", &written(&loaded, &board));
    assert_same_stack(&started.board, &board);

    // One changed, one taken away and one that was not there, in a file that has some already.
    let commands = [
        paint(LayerKind::Mask, Some(Side::Top), Some("Red")),
        paint(LayerKind::Mask, Some(Side::Bottom), None),
        paint(LayerKind::Silk, Some(Side::Bottom), Some("Black")),
    ];
    let board = edited(&started, &commands);
    let new = written(&started, &board);
    assert_eq!(new.matches("(color ").count(), 3, "{new}");
    assert_same_stack(&read("coloured-again", &new).board, &board);
}

/// Every sheet of every board made thicker, and read again as it was made.
#[test]
#[ignore = "needs the corpus"]
fn every_stack_of_the_corpus_is_saved() {
    let mut count = 0;
    for path in boards() {
        let loaded = load(&path);
        let stack = loaded.board.stackup.clone();
        let mut history = History::new(loaded.board.clone());
        let copper_count = loaded.board.copper().count();
        if stack.is_empty() && copper_count >= 2 {
            // Some are too thin for as many layers.
            let _ = history.apply(&Command::Stack(StackEdit::Start));
        }
        for (n, ply) in history.board().stackup.clone().iter().enumerate() {
            let to = match ply.kind {
                StackKind::Copper(_) => vec![SheetSetting::Thickness(70_000), SheetSetting::Use(CopperUse::Mixed)],
                StackKind::Finish if ply.thickness == 0 => vec![],
                StackKind::Finish => vec![SheetSetting::Permittivity(3.9)],
                kind => vec![
                    SheetSetting::Prepreg(kind == StackKind::Core),
                    SheetSetting::Thickness(123_456),
                    SheetSetting::LossTangent(0.0123),
                ],
            };
            for to in to {
                let edit = sheet(n, to.clone(), false);
                history
                    .apply(&edit)
                    .unwrap_or_else(|e| panic!("{} {n} {to:?}: {e}", path.display()));
            }
        }
        if Arc::ptr_eq(&history.board().stackup, &stack) {
            continue;
        }
        let new = written(&loaded, history.board());
        let folder = Folder::new("stack-corpus");
        let to = folder.0.join("a.kicad_pcb");
        std::fs::write(&to, new).unwrap();
        assert_same_stack(&load(&to).board, history.board());
        count += 1;
    }
    assert!(count > 100, "only {count} boards");
    println!("{count} boards");
}

/// KiCad opens a board with a changed stack, and saves it as it was meant.
#[test]
#[ignore = "needs KiCad and the corpus"]
fn kicad_reads_a_changed_stack() {
    let from = corpus().join("demos/royalblue54L_feather/RoyalBlue54L-Feather.kicad_pcb");
    let loaded = load(&from);
    let at = loaded
        .board
        .stackup
        .iter()
        .position(|s| s.kind == StackKind::Core)
        .unwrap();
    let commands = [
        sheet(at, SheetSetting::Thickness(200_000), true),
        sheet(at, SheetSetting::Permittivity(4.2), true),
    ];
    for (name, loaded, commands) in [
        ("changed", loaded, commands.to_vec()),
        ("started", bare_board(), vec![Command::Stack(StackEdit::Start)]),
    ] {
        let board = edited(&loaded, &commands);
        let folder = Folder::new(name);
        let path = folder.0.join("a.kicad_pcb");
        std::fs::write(&path, written(&loaded, &board)).unwrap();
        assert!(kicad(&["pcb", "upgrade", "--force", &shown(&path)]), "{name}");
        // What KiCad understood is what it writes.
        let kept = |b: &Board| {
            let sheets = b.stackup.iter().filter(|s| s.kind != StackKind::Finish);
            sheets.cloned().collect::<Vec<_>>()
        };
        let again = load(&path).board;
        assert_eq!(kept(&again), kept(&board), "{name}");
        assert_eq!(again.thickness, board.thickness, "{name}");
    }
}
