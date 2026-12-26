//! Design variants read from KiCad 10's own files, changed, saved, and given to KiCad again.
//!
//! `scripts/corpus.sh` fetches the files. Run with `cargo test --release -- --ignored`.

mod common;

use std::path::Path;
use std::sync::Arc;

use common::*;
use ecad_kicad::{load_board, load_schematic, save, write_board, write_schematic};
use ecad_model::*;

/// A copy of a folder of the corpus, which is never written to.
fn copied(folder: &str) -> Folder {
    let into = Folder::new("variants");
    for entry in std::fs::read_dir(corpus().join(folder)).unwrap() {
        let path = entry.unwrap().path();
        std::fs::copy(&path, into.0.join(path.file_name().unwrap())).unwrap();
    }
    into
}

/// What KiCad's parts list of a schematic says for one variant, one line for each part.
fn bom(schematic: &Path, variant: &str) -> Vec<String> {
    let out = schematic.with_file_name(format!("{variant}.csv"));
    let (s, o) = (schematic.to_str().unwrap(), out.to_str().unwrap());
    let mut args = vec![
        "sch",
        "export",
        "bom",
        "-o",
        o,
        "--fields",
        "Reference,Value",
        "--group-by",
        "",
        "--exclude-dnp",
    ];
    if !variant.is_empty() {
        args.extend(["--variant", variant]);
    }
    args.push(s);
    assert!(kicad(&args), "KiCad could not list the parts of {s}");
    std::fs::read_to_string(out)
        .unwrap()
        .lines()
        .skip(1)
        .map(str::to_owned)
        .collect()
}

fn symbol_instance<'a>(schematic: &'a Schematic, reference: &str) -> &'a SymbolInstance {
    let all = schematic
        .sheets
        .iter()
        .flat_map(|s| s.symbols.iter())
        .flat_map(|s| &s.instances);
    all.into_iter().find(|i| *i.reference == *reference).unwrap()
}

#[test]
#[ignore = "needs the corpus"]
fn variants_of_symbols_are_read_as_kicad_wrote_them() {
    let loaded = load_schematic(&corpus().join("qa/data/cli/variants/variants.kicad_sch")).unwrap();
    let names: Vec<_> = loaded.variants.iter().map(|v| &*v.name).collect();
    assert_eq!(names, ["Variant 1", "Variant2"]);
    assert_eq!(&*loaded.variants[0].description, "testing variant 1 description");
    let r1 = symbol_instance(&loaded.schematic, "R1");
    assert_eq!(
        variant_of(&r1.variants, "Variant 1").unwrap().field("Value"),
        Some("10K_V1")
    );
    assert_eq!(
        variant_of(&r1.variants, "Variant2").unwrap().field("Value"),
        Some("10K_V2")
    );
    let j1 = symbol_instance(&loaded.schematic, "J1");
    assert_eq!(variant_of(&j1.variants, "Variant 1").unwrap().do_not_fit, Some(true));
    assert!(variant_of(&j1.variants, "Variant2").is_none());
    let symbol = |reference: &str| {
        for (n, one) in loaded.schematic.instances.iter().enumerate() {
            let fitted = loaded.schematic.fitted("Variant 1", n);
            let mine = |s: &&Symbol| {
                s.instances
                    .iter()
                    .any(|i| i.path == one.path && *i.reference == *reference)
            };
            if let Some(found) = fitted.sheets[one.sheet].symbols.iter().find(mine) {
                return found.clone();
            }
        }
        panic!("there is no {reference}")
    };
    assert!(symbol("J1").do_not_fit && !symbol("R1").do_not_fit);
    let value = |s: &Symbol| {
        s.properties
            .iter()
            .find(|p| &*p.name == "Value")
            .unwrap()
            .text
            .text
            .clone()
    };
    assert_eq!(&*value(&symbol("R1")), "10K_V1");
    // Only the variant of a sheet is left out, as the model has none.
    let notes = loaded
        .notes
        .iter()
        .map(|n| format!("{n:?}"))
        .filter(|n| n.contains("variant"));
    assert_eq!(notes.count(), 1);
}

/// A part left out of one variant and given another value in the other is what KiCad lists after a save.
#[test]
#[ignore = "needs the corpus and KiCad"]
fn changed_variants_of_symbols_are_what_kicad_lists() {
    let folder = copied("qa/data/cli/variants");
    let top = folder.0.join("variants.kicad_sch");
    let loaded = load_schematic(&top).unwrap();
    assert!(
        write_schematic(&loaded, &loaded.schematic).unwrap().is_empty(),
        "nothing changed, nothing written"
    );
    let mut edited = loaded.schematic.clone();
    for sheet in Arc::make_mut(&mut edited.sheets) {
        for symbol in Arc::make_mut(&mut Arc::make_mut(sheet).symbols) {
            for instance in &mut symbol.instances {
                match &*instance.reference {
                    "R2" => instance.variants.push(PartVariant {
                        name: "Variant 1".into(),
                        do_not_fit: Some(true),
                        ..Default::default()
                    }),
                    "R1" => instance.variants[1].fields[0].1 = "22K".into(),
                    "J1" => instance.variants.clear(),
                    _ => {}
                }
            }
        }
    }
    for file in write_schematic(&loaded, &edited).unwrap() {
        save(&file.tree, &file.path).unwrap();
    }
    let read = load_schematic(&top).unwrap();
    assert_eq!(symbol_instance(&read.schematic, "R2").variants.len(), 1);
    let first = bom(&top, "Variant 1");
    assert!(
        !first.iter().any(|l| l.starts_with("\"R2\"")),
        "R2 is not fitted in Variant 1"
    );
    assert!(
        first.iter().any(|l| l.starts_with("\"J1\"")),
        "J1 is fitted in Variant 1 again"
    );
    assert!(bom(&top, "Variant2").contains(&"\"R1\",\"22K\"".to_owned()));
    assert!(
        bom(&top, "").iter().any(|l| l.starts_with("\"R2\"")),
        "R2 is fitted without a variant"
    );
}

/// Parts left out on a board, and another value, are what KiCad's position file gives for the variant.
#[test]
#[ignore = "needs the corpus and KiCad"]
fn changed_variants_of_footprints_are_what_kicad_places() {
    let folder = copied("qa/data/pcbnew/variant_test");
    let path = folder.0.join("variant_test.kicad_pcb");
    let loaded = load_board(&path).unwrap();
    let names: Vec<_> = loaded.board.variants.list.iter().map(|v| &*v.name).collect();
    assert_eq!(names, ["Variant A"]);
    let says = |dnp| {
        let parts = loaded.board.variants.parts.iter();
        let parts = parts.filter(move |(_, v)| variant_of(v, "Variant A").is_some_and(|v| v.do_not_fit == Some(dnp)));
        parts.map(|(uuid, _)| uuid.clone()).collect::<Vec<_>>()
    };
    let (left_out, fitted_again) = (says(true), says(false));
    assert!(!left_out.is_empty() && !fitted_again.is_empty());
    let fitted = loaded.board.fitted("Variant A");
    for (part, was) in fitted.footprints.iter().zip(loaded.board.footprints.iter()) {
        let wanted = left_out.contains(&part.uuid) || (was.flags.do_not_fit && !fitted_again.contains(&part.uuid));
        assert_eq!(part.flags.do_not_fit, wanted, "{}", part.reference());
    }

    // Take away what Variant A changes, leave out R3 in a new variant, give it another value, and add a variant.
    let mut edited = loaded.board.clone();
    let first = edited
        .footprints
        .iter()
        .find(|f| f.reference() == "R3")
        .unwrap()
        .clone();
    let mut parts: std::collections::HashMap<_, _> = (*edited.variants.parts).clone();
    parts.clear();
    parts.insert(
        first.uuid.clone(),
        vec![PartVariant {
            name: "Variant B".into(),
            do_not_fit: Some(true),
            fields: vec![("Value".into(), "47K".into())],
            ..Default::default()
        }],
    );
    edited.variants.parts = Arc::new(parts);
    let mut list = (*edited.variants.list).clone();
    list.push(Variant {
        name: "Variant B".into(),
        description: "Fewer parts".into(),
    });
    edited.variants.list = Arc::new(list);
    save(&write_board(&loaded, &edited).unwrap(), &path).unwrap();

    let read = load_board(&path).unwrap();
    let names: Vec<_> = read.board.variants.list.iter().map(|v| &*v.name).collect();
    assert_eq!(names, ["Variant A", "Variant B"]);
    assert_eq!(read.board.variants.parts.len(), 1);
    let positions = |variant: &str| {
        let out = folder.0.join(format!("{variant}.pos"));
        let (p, o) = (path.to_str().unwrap(), out.to_str().unwrap());
        assert!(kicad(&[
            "pcb",
            "export",
            "pos",
            "--format",
            "csv",
            "--exclude-dnp",
            "-o",
            o,
            "--variant",
            variant,
            p
        ]));
        std::fs::read_to_string(out).unwrap()
    };
    let b = positions("Variant B");
    assert!(!b.contains(&format!("\"{}\"", first.reference())), "{b}");
    let a = positions("Variant A");
    assert!(a.contains(&format!("\"{}\"", first.reference())), "{a}");
    let left_out = loaded.board.footprints.iter().filter(|f| f.flags.do_not_fit).count();
    assert_eq!(a.lines().count(), loaded.board.footprints.len() - left_out + 1, "{a}");
    assert_eq!(b.lines().count(), a.lines().count() - 1, "{b}");
}

/// The list in a project file is written as KiCad writes it, and nothing else in the file changes.
#[test]
#[ignore = "needs the corpus"]
fn the_list_of_variants_goes_into_the_project_file_and_nothing_else_changes() {
    let folder = copied("qa/data/cli/variants");
    let path = folder.0.join("variants.kicad_pro");
    let before = std::fs::read_to_string(&path).unwrap();
    let loaded = load_schematic(&folder.0.join("variants.kicad_sch")).unwrap();
    ecad_kicad::write_project_variants(&path, &loaded.variants).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    let mut list = loaded.variants.clone();
    list[1].name = "Variant 2".into();
    ecad_kicad::write_project_variants(&path, &list).unwrap();
    let read = load_schematic(&folder.0.join("variants.kicad_sch")).unwrap();
    assert_eq!(read.variants, list);
}
