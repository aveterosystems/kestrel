//! Files that were loaded, edited and saved here give KiCad the same boards, holes and netlists as before.
//!
//! `scripts/corpus.sh` fetches the files. Run with `cargo test --release -- --ignored`.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use common::*;
use ecad_kicad::{Error, SCHEMATIC_VERSION, Tree, length, load_board, load_schematic, quote, save};
use ecad_model::*;

/// Writes about 200 of the outermost lists again, half in place and half by taking them out and putting them back.
fn rewrite(path: &Path) {
    let mut tree = Tree::read(path).unwrap();
    let before = tree.to_bytes().into_owned();
    let items: Vec<_> = tree
        .root()
        .args()
        .filter(|n| n.is_list())
        .map(|n| (n.id(), n.span()))
        .collect();
    for (n, pair) in items.windows(2).step_by((items.len() / 200).max(1)).enumerate() {
        let (id, span) = pair[1].clone();
        let text = on_one_line(&String::from_utf8_lossy(&before[span]));
        if n % 2 == 0 {
            tree.replace(id, &text).unwrap();
        } else {
            tree.insert(0, Some(pair[0].0), &text).unwrap();
            tree.remove(id).unwrap();
        }
    }
    let saved = match save(&tree, path) {
        Err(Error::Newer { .. }) => return,
        saved => saved.unwrap(),
    };
    assert!(std::fs::read(saved.backup.unwrap()).unwrap() == before);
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

fn export(kind: &[&str], out: &Path, path: &Path) -> bool {
    std::fs::create_dir_all(out).unwrap();
    let out = format!("{}/", out.display());
    let args = [kind, &["-o", &out, path.to_str().unwrap()]].concat();
    (0..3).any(|_| kicad(&args))
}

fn first_difference(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) -> Option<String> {
    if !a.keys().eq(b.keys()) {
        return Some(format!("other files: {:?} {:?}", a.keys(), b.keys()));
    }
    let (name, one) = a.iter().find(|(name, text)| b[*name] != **text)?;
    let line = one.lines().zip(b[name].lines()).find(|(a, b)| a != b);
    Some(format!("{name}: {line:?}"))
}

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

        // A real change: one footprint moves by a millimetre, and KiCad has it there and nothing else changed.
        let once = |f: &&std::sync::Arc<Footprint>| {
            let same = loaded
                .board
                .footprints
                .iter()
                .filter(|o| o.reference() == f.reference());
            !f.reference().is_empty() && same.count() == 1 && !f.flags.not_in_positions
        };
        let Some(f) = loaded.board.footprints.iter().find(once) else {
            return;
        };
        let mut tree = Tree::read(path).unwrap();
        let at = tree
            .node(f.src.unwrap())
            .unwrap()
            .get("at")
            .unwrap()
            .arg(0)
            .unwrap()
            .id();
        tree.replace(at, &length(f.place.at.x + 1_000_000)).unwrap();
        let positions = |name: &str| {
            let to = out(name);
            let args = [
                "pcb",
                "export",
                "pos",
                "--units",
                "mm",
                "--format",
                "csv",
                "-o",
                to.to_str().unwrap(),
            ];
            kicad(&[&args[..], &[copy.to_str().unwrap()]].concat());
            std::fs::read_to_string(to).unwrap_or_default()
        };
        let before = positions("before.csv");
        save(&tree, &copy).unwrap();
        let after = positions("after.csv");
        let changed: Vec<_> = before.lines().zip(after.lines()).filter(|(a, b)| a != b).collect();
        let x = |line: &str| nm(line.rsplit(',').nth(3).unwrap());
        match changed[..] {
            // Not every footprint is in the list.
            [] if !before.contains(&format!("\"{}\"", f.reference())) => {}
            [(a, b)] if x(b) - x(a) == 1_000_000 && before.lines().count() == after.lines().count() => {
                moved.fetch_add(1, Relaxed);
            }
            _ => fail(format!("{} moved: {changed:?}", f.reference())),
        }
    });
    println!("{compared:?} boards compared, and a footprint moved on {moved:?}");
    let wrong = wrong.into_inner().unwrap();
    wrong.iter().for_each(|w| println!("{w}"));
    assert!(wrong.is_empty());
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn saved_schematics_make_the_same_netlists() {
    let (_folder, sheets) = copied_sheets();
    let loaded = sheets.iter().filter_map(|p| load_schematic(p).ok());
    let used: Vec<PathBuf> = loaded
        .flat_map(|l| l.files.into_iter().skip(1).map(|f| f.path.canonicalize().unwrap()))
        .collect();
    // Those that no other sheet uses, and that are not newer than may be saved.
    let known = |p: &&PathBuf| Tree::read(p).is_ok_and(|t| t.version() <= SCHEMATIC_VERSION);
    let tops = sheets.iter().filter(|p| !used.contains(&p.canonicalize().unwrap()));
    let tops: Vec<_> = tops.filter(known).collect();
    let out = |path: &Path, name: &str| path.with_extension(name);
    let net = |path: &Path, name: &str| {
        let to = out(path, name);
        let args = [
            "sch",
            "export",
            "netlist",
            "--format",
            "kicadsexpr",
            "-o",
            to.to_str().unwrap(),
        ];
        (0..3).any(|_| kicad(&[&args[..], &[path.to_str().unwrap()]].concat()) && to.exists());
        let text = std::fs::read_to_string(to).unwrap_or_default();
        let lines = text.lines().filter(|l| !l.contains("(date") && !l.contains("(source"));
        lines.map(str::to_owned).collect::<Vec<_>>()
    };
    let before = Mutex::new(BTreeMap::new());
    each(&tops, |path| {
        before.lock().unwrap().insert(path.to_path_buf(), net(path, "before"));
    });
    // Only once all are done, as sheets share files.
    each(&sheets, |path| rewrite(path));
    let wrong = Mutex::new(Vec::new());
    let (compared, changed) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let before = before.into_inner().unwrap();
    each(&tops, |path| {
        let (before, after) = (&before[*path], net(path, "after"));
        if before.is_empty() {
            return;
        }
        compared.fetch_add(1, Relaxed);
        if *before != after {
            let line = before.iter().zip(&after).find(|(a, b)| a != b);
            wrong.lock().unwrap().push(format!("{}: {line:?}", shown(path)));
        }
    });
    // A real change: a new value.
    each(&tops, |path| {
        let mut l = load_schematic(path).unwrap();
        let sheet = l.schematic.sheets[0].clone();
        let part = sheet.symbols.iter().find(|s| {
            let power = s
                .def
                .is_none_or(|d| sheet.library[d].power || sheet.library[d].units.iter().any(|u| u.unit > 1));
            // KiCad works the value of a simulated part out from its other fields.
            let simulated = s.properties.iter().any(|p| p.name.starts_with("Sim."));
            !power
                && !simulated
                && s.on_board
                && !s.instances[0].reference.starts_with('#')
                && !s.instances[0].reference.ends_with('?')
        });
        let value = part.and_then(|s| s.properties.iter().find(|p| &*p.name == "Value"));
        // Files from before KiCad 7 have the value a second time, which wins.
        let Some(value) = value.filter(|_| l.files[0].tree.version() >= 20221002) else {
            return;
        };
        let before = net(path, "before");
        let word = l.files[0]
            .tree
            .node(value.text.src.unwrap())
            .unwrap()
            .arg(1)
            .unwrap()
            .id();
        l.files[0].tree.replace(word, &quote("a \"new\" value")).unwrap();
        save(&l.files[0].tree, path).unwrap();
        let after = net(path, "after");
        // The uuids of a part's units come in no fixed order.
        let uuids = |l: &str| l.trim().starts_with("(tstamps") || l.trim().starts_with('"');
        let new: Vec<_> = after.iter().filter(|a| !before.contains(a) && !uuids(a)).collect();
        if !before.is_empty() {
            changed.fetch_add(1, Relaxed);
            let right = new.len() == 1 && new[0].trim() == r#"(value "a \"new\" value")"#;
            // KiCad 10.0.0 loses this one, as another field differs from it only in case.
            if !right && !path.ends_with("issue23952.kicad_sch") {
                wrong
                    .lock()
                    .unwrap()
                    .push(format!("{}: {new:?} after a new value", shown(path)));
            }
        }
    });
    println!("{compared:?} schematics compared, and a value changed on {changed:?}");
    let wrong = wrong.into_inner().unwrap();
    wrong.iter().for_each(|w| println!("{w}"));
    assert!(wrong.is_empty());
}
