//! Files come back exactly as they were, and changed ones as KiCad would write them.
//!
//! `scripts/corpus.sh` fetches the files. Run with `cargo test --release -- --ignored`.

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use common::*;
use ecad_kicad::Tree;

fn is_kicad(name: &str) -> bool {
    const ENDINGS: &str = ".kicad_pcb .kicad_sch .kicad_sym .kicad_mod .kicad_dru .kicad_wks lib-table";
    ENDINGS.split(' ').any(|e| name.ends_with(e))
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
    let odd = Mutex::new(Vec::new());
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
    let (checked, off) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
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
            checked.fetch_add(1, Relaxed);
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
