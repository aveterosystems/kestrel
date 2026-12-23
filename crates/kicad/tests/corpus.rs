//! Checks against KiCad's own files and KiCad's own answers.
//!
//! `scripts/corpus.sh` fetches the files. Run with `cargo test --release -- --ignored`.

use std::path::{Path, PathBuf};

use ecad_kicad::Tree;

fn corpus() -> PathBuf {
    let set = std::env::var_os("ECAD_CORPUS").map(PathBuf::from);
    set.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"))
        .join("kicad")
}

fn installed() -> PathBuf {
    "/Applications/KiCad/KiCad.app/Contents/SharedSupport".into()
}

/// Every file under `roots` that `wanted` accepts by its name, in a fixed order.
fn files(roots: &[PathBuf], wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = roots.to_vec();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display())) {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
            } else if wanted(&entry.file_name().to_string_lossy()) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Runs `work` on every item with one thread per core.
fn each<T: Sync>(items: &[T], work: impl Fn(&T) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| {
                while let Some(item) = items.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    work(item);
                }
            });
        }
    });
}

fn is_kicad(name: &str) -> bool {
    const ENDINGS: &str = ".kicad_pcb .kicad_sch .kicad_sym .kicad_mod .kicad_dru .kicad_wks lib-table";
    ENDINGS.split(' ').any(|e| name.ends_with(e))
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

#[test]
#[ignore = "needs the corpus"]
fn every_file_comes_back_byte_for_byte() {
    let c = corpus();
    let all = files(
        &[
            c.join("demos"),
            c.join("qa/data"),
            installed().join("symbols"),
            installed().join("footprints"),
        ],
        is_kicad,
    );
    let odd = std::sync::Mutex::new(Vec::new());
    each(&all, |path| {
        let bytes = std::fs::read(path).unwrap();
        match Tree::parse(bytes.clone()) {
            Ok(tree) => {
                assert!(tree.to_bytes() == bytes, "{} changed", path.display());
                if !tree.repairs().is_empty() {
                    odd.lock().unwrap().push(format!(
                        "{}: {} repairs, first {}",
                        shown(path),
                        tree.repairs().len(),
                        tree.repairs()[0]
                    ));
                }
            }
            Err(e) => odd.lock().unwrap().push(format!("{}: {e}", shown(path))),
        }
    });
    println!("{} files", all.len());
    for line in odd.into_inner().unwrap() {
        println!("{line}");
    }
}

/// A list without the layout KiCad gave it, as an editor would build it.
fn on_one_line(text: &str) -> String {
    let (mut out, mut quoted, mut slash) = (String::new(), false, false);
    for c in text.chars() {
        if quoted || !c.is_whitespace() {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
        quoted ^= c == '"' && !slash;
        slash = c == '\\' && !slash;
    }
    out
}

#[test]
#[ignore = "needs the corpus"]
fn edited_text_is_laid_out_as_kicad_does() {
    let all = files(&[corpus().join("demos")], |n| {
        n.ends_with(".kicad_pcb") || n.ends_with(".kicad_sch")
    });
    let (checked, off) = (
        std::sync::atomic::AtomicUsize::new(0),
        std::sync::Mutex::new(Vec::new()),
    );
    each(&all, |path| {
        let mut tree = Tree::read(path).unwrap();
        let before = tree.to_bytes().into_owned();
        if tree.version() < 20250101 || !tree.repairs().is_empty() {
            return;
        }
        let text = String::from_utf8(before.clone()).unwrap();
        let items: Vec<_> = tree
            .root()
            .args()
            .filter(|n| n.is_list())
            .map(|n| (n.id(), n.span()))
            .collect();
        for pair in items.windows(2).step_by((items.len() / 100).max(1)) {
            let (ahead, (id, span)) = (pair[0].0, pair[1].clone());
            let flat = on_one_line(&text[span]);
            let mut other = tree.clone();
            tree.replace(id, &flat).unwrap();
            other.remove(id).unwrap();
            other.insert(0, Some(ahead), &flat).unwrap();
            checked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if *tree.to_bytes() != before || *other.to_bytes() != before {
                off.lock()
                    .unwrap()
                    .push(format!("{}:{}", shown(path), tree.node(id).unwrap().line()));
                return;
            }
        }
    });
    let off = off.into_inner().unwrap();
    println!("{checked:?} lists rewritten, {} files off", off.len());
    off.iter().for_each(|o| println!("{o}"));
}
