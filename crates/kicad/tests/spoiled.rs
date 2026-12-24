//! Damaged files give an error or what could be read of them, never a panic.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use common::*;
use ecad_kicad::{Tree, load_board, load_schematic, load_symbols};

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files").join(name)
}

/// A few changes to a file, the same ones on every run.
fn spoil(text: &mut Vec<u8>, random: &mut impl FnMut(usize) -> usize) {
    for _ in 0..=random(4) {
        let at = random(text.len());
        let end = (at + random(60)).min(text.len());
        match random(7) {
            0 => drop(text.drain(at..end)),
            1 => text[at] = random(256) as u8,
            2 => text.insert(at, b"()\"\\#\n"[random(6)]),
            3 => {
                let copy = text[at..end].to_vec();
                let to = random(text.len());
                text.splice(to..to, copy);
            }
            4 => text.truncate(at.max(1)),
            // Numbers that do not fit, and ones that are not numbers.
            5 => {
                let number = [
                    "-1",
                    "1e99",
                    "99999999999999999999",
                    "nan",
                    "-0.0000001",
                    "9223372036854.7",
                ][random(6)];
                let from = text[at..].iter().position(u8::is_ascii_digit).map_or(at, |n| at + n);
                let to = text[from..].iter().position(|c| !c.is_ascii_digit() && *c != b'.');
                let to = to.map_or(text.len(), |n| from + n);
                text.splice(from..to, number.bytes());
            }
            _ => {
                let other = random(text.len());
                text.swap(at, other);
            }
        }
        if text.is_empty() {
            text.push(b'(');
        }
    }
}

/// Spoils each file `rounds` times. Gives how many could still be read.
fn read_spoiled(files: &[PathBuf], rounds: usize) -> usize {
    let folder = Folder::new("spoiled");
    std::fs::copy(file("below.kicad_sch"), folder.0.join("below.kicad_sch")).unwrap();
    let read = AtomicUsize::new(0);
    let numbered: Vec<_> = files.iter().enumerate().collect();
    each(&numbered, |&(n, from)| {
        let whole = std::fs::read(from).unwrap();
        let ending = from.extension().unwrap().to_str().unwrap();
        let path = folder.0.join(format!("{n}.{ending}"));
        let mut state = 0x9e37_79b9_7f4a_7c15_u64 + n as u64;
        let mut random = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below as u64) as usize
        };
        for _ in 0..rounds {
            let mut text = whole.clone();
            spoil(&mut text, &mut random);
            std::fs::write(&path, &text).unwrap();
            let Ok(tree) = Tree::parse(text.clone()) else { continue };
            // An untouched file comes back as it was found, however damaged.
            assert!(tree.to_bytes() == text);
            // The spoiled file stays behind for whoever looks into the panic.
            let done = std::panic::catch_unwind(|| match ending {
                "kicad_pcb" => load_board(&path).is_ok(),
                "kicad_sch" => load_schematic(&path).is_ok(),
                _ => load_symbols(&path).is_ok(),
            });
            let Ok(done) = done else {
                let kept = std::env::temp_dir().join(format!("spoiled.{ending}"));
                std::fs::copy(&path, &kept).unwrap();
                panic!("{} from {}", kept.display(), from.display());
            };
            read.fetch_add(done as usize, Relaxed);
        }
    });
    read.into_inner()
}

#[test]
fn spoiled_files_give_errors_and_not_panics() {
    let names = [
        "new.kicad_pcb",
        "old.kicad_pcb",
        "top.kicad_sch",
        "below.kicad_sch",
        "old.kicad_sch",
        "small.kicad_sym",
    ];
    let read = read_spoiled(&names.map(file), 300);
    assert!(read > 300, "hardly any file was read: {read}");
}

#[test]
#[ignore = "needs the corpus"]
fn spoiled_files_of_the_corpus_give_errors_and_not_panics() {
    let mut all = files(&[corpus().join("demos"), corpus().join("qa/data")], |n| {
        [".kicad_pcb", ".kicad_sch", ".kicad_sym"]
            .iter()
            .any(|e| n.ends_with(e))
    });
    all.retain(|p| p.metadata().unwrap().len() < 300_000);
    let rounds = std::env::var("ROUNDS").map_or(20, |n| n.parse().unwrap());
    let read = read_spoiled(&all, rounds);
    println!("{} files spoiled {rounds} times each, {read} still read", all.len());
}

#[test]
fn deep_nesting_does_not_run_out_of_stack() {
    let folder = Folder::new("deep");
    for (head, name) in [
        ("kicad_pcb", "a.kicad_pcb"),
        ("kicad_sch", "a.kicad_sch"),
        ("kicad_symbol_lib", "a.kicad_sym"),
    ] {
        for word in ["(", "(footprint \"a\" (at 0 0) ", "(symbol \"a\" ", "(group ", "(pad "] {
            let path = folder.0.join(name);
            std::fs::write(&path, format!("({head} (version 20240101) {}", word.repeat(100_000))).unwrap();
            let _ = match name.rsplit('.').next().unwrap() {
                "kicad_pcb" => load_board(&path).map(|_| ()),
                "kicad_sch" => load_schematic(&path).map(|_| ()),
                _ => load_symbols(&path).map(|_| ()),
            };
        }
    }
}
