//! A project copied under a new name: what goes along, what is named anew, and what KiCad makes of it.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::*;
use ecad_kicad::{Error, ProjectFiles};

fn put(folder: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn names(folder: &Path) -> Vec<String> {
    let all = files(&[folder.to_owned()], |_| true);
    let name = |p: &std::path::PathBuf| shown(p.strip_prefix(folder).unwrap()).replace('\\', "/");
    all.iter().map(name).collect()
}

#[test]
fn the_copy_has_its_new_name_everywhere() {
    let dir = Folder::new("project-copy");
    let old = dir.0.join("old");
    let sheet =
        "(kicad_sch (sheet (property \"Sheetfile\" \"sub/part.kicad_sch\")) (instances (project \"old\" (path))))";
    put(
        &old,
        &[
            (
                "old.kicad_pro",
                "{\"meta\": {\"filename\": \"old.kicad_pro\"}, \"page_layout_descr_file\": \"../a.kicad_wks\"}",
            ),
            ("old.kicad_sch", sheet),
            (
                "sub/part.kicad_sch",
                "(kicad_sch (instances (project \"old\" (path)) (project \"other\" (path))))",
            ),
            ("old.kicad_pcb", "(kicad_pcb (model \"${KIPRJMOD}/../3d/a.step\"))"),
            ("old.kicad_dru", "(version 1)"),
            ("old.simulation.json", "{}"),
            ("old.kestrel", "{}"),
            ("old.kicad_sym", "(kicad_symbol_lib)"),
            ("old notes.txt", "about \"old.kicad_pcb\""),
            ("libs/a.pretty/old.kicad_mod", "(footprint)"),
            (".git/HEAD", ""),
            ("~old.kicad_pcb.lck", ""),
            ("old.kicad_pcb-bak", ""),
            ("old-backups/old.zip", ""),
            ("fp-info-cache", ""),
        ],
    );
    let real = shown(&fs::canonicalize(&old).unwrap());
    let real = real.trim_start_matches(r"\\?\").replace('\\', "/");
    let table = format!("(lib (uri \"${{KIPRJMOD}}/old.kicad_sym\")) (lib (uri \"{real}/libs/a.pretty\"))");
    fs::write(old.join("fp-lib-table"), table).unwrap();

    let found = ProjectFiles::beside(&old.join("old.kicad_pcb")).unwrap();
    // Windows allows no quotation marks in names.
    let name = if cfg!(windows) { "a 'new' one" } else { "a \"new\" one" };
    let quoted = name.replace('"', "\\\"");
    let new = dir.0.join(name);
    let edited = "(kicad_pcb (model \"${KIPRJMOD}/../3d/b.step\"))";
    let edited = vec![
        (old.join("old.kicad_pcb"), edited.into()),
        (
            old.join("sub/new.kicad_sch"),
            "(kicad_sch (instances (project \"old\")))".into(),
        ),
    ];
    found.copy_to(&new, edited).unwrap();
    assert_eq!(
        names(&new),
        [
            &format!("{name}.kestrel"),
            &format!("{name}.kicad_dru"),
            &format!("{name}.kicad_pcb"),
            &format!("{name}.kicad_pro"),
            &format!("{name}.kicad_sch"),
            &format!("{name}.simulation.json"),
            "fp-lib-table",
            "libs/a.pretty/old.kicad_mod",
            "old notes.txt",
            "old.kicad_sym",
            "sub/new.kicad_sch",
            "sub/part.kicad_sch",
        ]
    );
    assert_eq!(found.count(), 11);
    let read = |name: &str| fs::read_to_string(new.join(name)).unwrap();
    assert_eq!(
        read(&format!("{name}.kicad_pro")),
        format!(
            "{{\"meta\": {{\"filename\": \"{quoted}.kicad_pro\"}}, \"page_layout_descr_file\": \"{real}/../a.kicad_wks\"}}"
        )
    );
    assert_eq!(
        read(&format!("{name}.kicad_pcb")),
        format!("(kicad_pcb (model \"{real}/../3d/b.step\"))")
    );
    let part = read("sub/part.kicad_sch");
    assert!(part.contains(&format!("(project \"{quoted}\"")) && part.contains("(project \"other\""));
    assert!(read("sub/new.kicad_sch").contains(&format!("(project \"{quoted}\"")));
    assert!(read(&format!("{name}.kicad_sch")).contains("sub/part.kicad_sch"));
    assert_eq!(read("old notes.txt"), "about \"old.kicad_pcb\"");
    let table = read("fp-lib-table");
    assert!(table.contains("${KIPRJMOD}/old.kicad_sym") && table.contains(&format!("{quoted}/libs/a.pretty")));
    // The original is as it was.
    assert_eq!(fs::read_to_string(old.join("old.kicad_sch")).unwrap(), sheet);
}

#[test]
fn nothing_is_written_over_or_left_half_done() {
    let dir = Folder::new("project-refused");
    let old = dir.0.join("old");
    put(
        &old,
        &[
            (
                "old.kicad_sch",
                "(kicad_sch (property \"Sheetfile\" \"../far.kicad_sch\"))",
            ),
            ("other.kicad_sch", ""),
        ],
    );
    put(&dir.0, &[("there/kept.txt", "")]);
    let copy = |to: &str| {
        ProjectFiles::beside(&old.join("old.kicad_sch"))
            .unwrap()
            .copy_to(&dir.0.join(to), vec![])
    };
    assert!(matches!(copy("new"), Err(Error::Outside(sheet)) if sheet == "../far.kicad_sch"));
    assert!(matches!(copy("there"), Err(Error::File(..))));
    fs::write(old.join("old.kicad_sch"), "(kicad_sch)").unwrap();
    // The folder has another project of that name.
    assert!(matches!(copy("other"), Err(Error::File(..))));
    let mut left: Vec<_> = fs::read_dir(&dir.0).unwrap().map(|f| f.unwrap().file_name()).collect();
    left.sort();
    assert_eq!(left, ["old", "there"]);
    // Into its own folder is fine.
    copy("old/new").unwrap();
    assert_eq!(names(&old.join("new")), ["new.kicad_sch", "other.kicad_sch"]);
}

/// What KiCad says is joined to what, without the head that names the file.
fn netlist(schematic: &Path, to: &Path) -> String {
    assert!(kicad(&[
        "sch",
        "export",
        "netlist",
        "-o",
        &shown(to),
        &shown(schematic)
    ]));
    let text = fs::read_to_string(to).unwrap();
    let parts = text.find("(components").unwrap();
    text[parts..].to_owned()
}

/// How many faults of each kind KiCad finds on the board, and between it and the schematic.
fn faults(schematic: &Path, to: &Path) -> BTreeMap<String, usize> {
    let board = shown(&schematic.with_extension("kicad_pcb"));
    let args = [
        "pcb",
        "drc",
        "--schematic-parity",
        "--severity-all",
        "--format",
        "json",
        "-o",
    ];
    assert!(kicad(&[&args[..], &[&shown(to), &board]].concat()));
    let text = fs::read_to_string(to).unwrap();
    let mut counts = BTreeMap::new();
    for kind in text
        .split("\"type\": \"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
    {
        *counts.entry(kind.to_owned()).or_default() += 1;
    }
    counts
}

#[test]
#[ignore = "needs KiCad and the corpus"]
fn kicad_reads_the_copy_like_the_original() {
    let dir = Folder::new("project-kicad");
    for demo in ["video", "complex_hierarchy", "pic_programmer"] {
        // KiCad puts locks beside what it reads, so it only ever sees copies.
        let old = dir.0.join(demo);
        copy_folder(&corpus().join("demos").join(demo), &old);
        let from = old.join(demo).with_extension("kicad_sch");
        let new = dir.0.join("Renamed board");
        ProjectFiles::beside(&from).unwrap().copy_to(&new, vec![]).unwrap();
        let copy = new.join("Renamed board.kicad_sch");
        let list = dir.0.join("a.net");
        let (before, after) = (netlist(&from, &list), netlist(&copy, &list));
        assert!(before.contains("(comp"));
        // The top sheet is the one file with a new name.
        let before = before.replace(&format!("\"{demo}.kicad_sch"), "\"Renamed board.kicad_sch");
        for (a, b) in before.lines().zip(after.lines()) {
            assert_eq!(a.replace(&shown(&old), ""), b.replace(&shown(&new), ""), "{demo}");
        }
        assert_eq!(before.lines().count(), after.lines().count());
        assert_eq!(faults(&from, &list), faults(&copy, &list), "{demo}");
        fs::remove_dir_all(&new).unwrap();
    }
}

fn copy_folder(from: &Path, to: &Path) {
    for file in files(&[from.to_owned()], |_| true) {
        let to = to.join(file.strip_prefix(from).unwrap());
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(file, to).unwrap();
    }
}
