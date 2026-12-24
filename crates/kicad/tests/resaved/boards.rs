//! Gerbers, holes and positions of boards.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use ecad_kicad::{Tree, length, load_board, save};
use ecad_model::*;

use crate::common::*;
use crate::{nothing_wrong, rewrite};

#[test]
#[ignore = "needs the corpus and KiCad"]
fn saved_boards_make_the_same_gerbers_and_holes() {
    let only = std::env::var("ONLY").unwrap_or_default();
    let mut all = files(&[corpus().join("demos"), corpus().join("qa/data/pcbnew")], |n| {
        n.ends_with(".kicad_pcb") && n.contains(&only)
    });
    all.retain(|p| p.metadata().unwrap().len() < 20_000_000);
    let (wrong, compared, moved) = (Mutex::new(Vec::new()), AtomicUsize::new(0), AtomicUsize::new(0));
    each(&all, |path| {
        let Ok(loaded) = load_board(path) else { return };
        let fail = |what: String| wrong.lock().unwrap().push(format!("{}: {what}", shown(path)));
        let (folder, copy) = copy_of(path);
        let out = |name: &str| folder.0.join(name);
        if !export(&["pcb", "export", "gerbers"], &out("before"), &copy) {
            return;
        }
        export(&["pcb", "export", "drill"], &out("before"), &copy);
        rewrite(&copy);
        export(&["pcb", "export", "gerbers"], &out("after"), &copy);
        export(&["pcb", "export", "drill"], &out("after"), &copy);
        compared.fetch_add(1, Relaxed);
        if let Some(d) = first_difference(&written(&out("before")), &written(&out("after"))) {
            fail(d);
        }
        match move_a_footprint(path, &copy, &loaded.board) {
            Some(Ok(())) => _ = moved.fetch_add(1, Relaxed),
            Some(Err(what)) => fail(what),
            None => {}
        }
    });
    println!("{compared:?} boards compared, and a footprint moved on {moved:?}");
    nothing_wrong(wrong);
}

/// A real change: one footprint moves by a millimetre, and KiCad has it there and nothing else changed.
/// `None` when no footprint will do, or the one that does is not in KiCad's list.
fn move_a_footprint(path: &Path, copy: &Path, board: &Board) -> Option<Result<(), String>> {
    let once = |f: &&std::sync::Arc<Footprint>| {
        let same = board.footprints.iter().filter(|o| o.reference() == f.reference());
        !f.reference().is_empty() && same.count() == 1 && !f.flags.not_in_positions
    };
    let f = board.footprints.iter().find(once)?;
    let mut tree = Tree::read(path).unwrap();
    let place = tree.node(f.src.unwrap()).unwrap().get("at").unwrap();
    let at = place.arg(0).unwrap().id();
    tree.replace(at, &length(f.place.at.x + 1_000_000)).unwrap();
    let before = positions(copy, "before");
    save(&tree, copy).unwrap();
    let after = positions(copy, "after");
    let changed: Vec<_> = before.lines().zip(after.lines()).filter(|(a, b)| a != b).collect();
    let x = |line: &str| nm(line.rsplit(',').nth(3).unwrap());
    match changed[..] {
        // Not every footprint is in the list.
        [] if !before.contains(&format!("\"{}\"", f.reference())) => None,
        [(a, b)] if x(b) - x(a) == 1_000_000 && before.lines().count() == after.lines().count() => Some(Ok(())),
        _ => Some(Err(format!("{} moved: {changed:?}", f.reference()))),
    }
}

/// KiCad's list of where the parts are.
fn positions(board: &Path, name: &str) -> String {
    let to = board.with_file_name(format!("{name}.csv"));
    let args = ["pcb", "export", "pos", "--units", "mm", "--format", "csv", "-o"];
    kicad(&[&args[..], &[to.to_str().unwrap(), board.to_str().unwrap()]].concat());
    std::fs::read_to_string(to).unwrap_or_default()
}

fn export(kind: &[&str], out: &Path, path: &Path) -> bool {
    std::fs::create_dir_all(out).unwrap();
    let out = format!("{}/", out.display());
    let args = [kind, &["-o", &out, path.to_str().unwrap()]].concat();
    kicad(&args)
}

/// What KiCad wrote into a folder, without the lines that say when and from where.
fn written(folder: &Path) -> BTreeMap<String, String> {
    const DATED: [&str; 7] = [
        "CreationDate",
        "Created by",
        "DRILL file",
        "(date",
        "(source",
        "creationDate",
        "CreationTime",
    ];
    let read = |path: PathBuf| {
        let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
        let lines = text.lines().filter(|l| !DATED.iter().any(|d| l.contains(d)));
        let name = path.strip_prefix(folder).unwrap().display().to_string();
        (name, lines.collect::<Vec<_>>().join("\n"))
    };
    files(&[folder.to_owned()], |_| true).into_iter().map(read).collect()
}

fn first_difference(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) -> Option<String> {
    if !a.keys().eq(b.keys()) {
        return Some(format!("other files: {:?} {:?}", a.keys(), b.keys()));
    }
    let (name, one) = a.iter().find(|(name, text)| b[*name] != **text)?;
    let line = one.lines().zip(b[name].lines()).find(|(a, b)| a != b);
    Some(format!("{name}: {line:?}"))
}
