//! Our PDFs of KiCad's demo projects beside those that `kicad-cli` makes of the same files: as many pages, of the same
//! sizes, with the same words on them.
//!
//! Needs the corpus from `scripts/corpus.sh`, `kicad-cli` (or `$KICAD_CLI`) and `pdfinfo` and `pdftotext` from
//! Poppler. `cargo test --release -p ecad-pdf --test against_kicad -- --ignored --nocapture` prints what differs.
//! `ONLY=video,complex` takes the projects with these words in their names. Both PDFs of each project stay in
//! the target folder, as `ours.pdf` and `kicad.pdf` beside each other.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};

use ecad_fab::{Options, Program, Progress};
use ecad_model::LayerId;
use ecad_nets::Nets;
use ecad_pdf::{About, BoardLook, SheetLook, board, schematic};
use ecad_render::SheetStyle;

/// The projects that are compared: their folder in the corpus and the name of their files.
const PROJECTS: [(&str, &str); 6] = [
    ("demos/complex_hierarchy", "complex_hierarchy"),
    ("demos/video", "video"),
    ("demos/kit-dev-coldfire-xilinx_5213", "kit-dev-coldfire-xilinx_5213"),
    ("demos/ecc83", "ecc83-pp"),
    ("demos/pic_programmer", "pic_programmer"),
    // With a table.
    ("qa/data/eeschema/issue23840", "BusAndVectors"),
];

/// The share of KiCad's words that must be in ours. Some differ by how texts are broken into lines.
const WORDS_FOUND: f64 = 0.97;

#[test]
#[ignore = "needs the KiCad corpus, kicad-cli and Poppler"]
fn schematics_have_the_pages_and_words_of_kicads() {
    for (folder, name) in wanted() {
        let work = copy_of(&folder, &name);
        let source = work.join(format!("{name}.kicad_sch"));
        let theirs = work.join("kicad.pdf");
        kicad(&["sch", "export", "pdf", "--black-and-white"], &source, &theirs);
        let loaded = ecad_kicad::load_schematic(&source).expect("the schematic");
        let nets = Arc::new(Nets::build(&loaded.schematic));
        let look = SheetLook {
            style: SheetStyle::default(),
            theme: None,
        };
        let made = schematic(&loaded.schematic, &nets, &look, &about(&name), &Progress::default());
        let ours = work.join("ours.pdf");
        std::fs::write(&ours, made.expect("not stopped").expect("a PDF")).unwrap();
        compare(&name, &ours, &theirs);
    }
}

#[test]
#[ignore = "needs the KiCad corpus, kicad-cli and Poppler"]
fn boards_have_the_pages_and_sizes_of_kicads() {
    let has_board = |(folder, name): &(PathBuf, String)| folder.join(format!("{name}.kicad_pcb")).exists();
    for (folder, name) in wanted().into_iter().filter(has_board) {
        let work = copy_of(&folder, &name);
        let source = work.join(format!("{name}.kicad_pcb"));
        let theirs = work.join("kicad-board.pdf");
        let layers = "F.Cu,B.Cu,F.SilkS,B.SilkS";
        let options = ["--mode-multipage", "--layers", layers, "--cl", "Edge.Cuts", "--ibt"];
        kicad(&[&["pcb", "export", "pdf"][..], &options].concat(), &source, &theirs);
        let loaded = ecad_kicad::load_board(&source).expect("the board").board;
        let id = |name: &str| loaded.layer(name).expect("the layer");
        let look = BoardLook {
            layers: layers.split(',').map(id).collect::<Vec<LayerId>>(),
            together: false,
            fit: false,
            frame: true,
            piece: None,
            colours: None,
            options: Options::new(name.clone(), program()),
            file: format!("{name}.kicad_pcb"),
        };
        let made = board(&loaded, &look, &about(&name), &Progress::default());
        let ours = work.join("ours-board.pdf");
        std::fs::write(&ours, made.expect("not stopped").expect("a PDF")).unwrap();
        let (our_pages, their_pages) = (pages(&ours), pages(&theirs));
        println!("{name}: board pages {our_pages:?}, KiCad's {their_pages:?}");
        assert_eq!(our_pages, their_pages, "{name}");
    }
}

/// Every page is as large, and nearly all of KiCad's words are in ours.
fn compare(name: &str, ours: &Path, theirs: &Path) {
    let (our_pages, their_pages) = (pages(ours), pages(theirs));
    assert_eq!(our_pages, their_pages, "{name}: the pages and their sizes");
    let (our_words, their_words) = (words(ours), words(theirs));
    let missing: Vec<_> = their_words.difference(&our_words).collect();
    let found = 1.0 - missing.len() as f64 / their_words.len().max(1) as f64;
    println!(
        "{name}: {} pages, {} of KiCad's {} words found ({:.1}%), missing {missing:?}",
        our_pages.len(),
        their_words.len() - missing.len(),
        their_words.len(),
        found * 100.0
    );
    assert!(found >= WORDS_FOUND, "{name}: only {:.1}% of the words", found * 100.0);
}

/// The size of each page in whole points.
fn pages(pdf: &Path) -> Vec<(i64, i64)> {
    let info = run(Command::new("pdfinfo").args(["-f", "1", "-l", "9999"]).arg(pdf));
    let size = |line: &str| {
        let rest = line.split_once("size:")?.1;
        let mut numbers = rest.split_whitespace().filter_map(|w| w.parse::<f64>().ok());
        Some((numbers.next()?.round() as i64, numbers.next()?.round() as i64))
    };
    info.lines()
        .filter(|l| l.starts_with("Page "))
        .filter_map(size)
        .collect()
}

/// Every word of three letters or more.
fn words(pdf: &Path) -> BTreeSet<String> {
    let text = run(Command::new("pdftotext").arg(pdf).arg("-"));
    let words = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3);
    words.map(str::to_owned).collect()
}

fn run(command: &mut Command) -> String {
    let out = command.output().expect("the program runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn kicad(args: &[&str], source: &Path, to: &Path) {
    if to.exists() {
        return;
    }
    let out = Command::new(kicad_cli())
        .args(args)
        .arg("-o")
        .arg(to)
        .arg(source)
        .output()
        .expect("kicad-cli runs");
    assert!(to.exists(), "kicad-cli: {}", String::from_utf8_lossy(&out.stderr));
}

fn kicad_cli() -> PathBuf {
    let usual = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
    let found = if Path::new(usual).exists() { usual } else { "kicad-cli" };
    std::env::var_os("KICAD_CLI").map_or(found.into(), PathBuf::from)
}

fn wanted() -> Vec<(PathBuf, String)> {
    let only = std::env::var("ONLY").unwrap_or_default();
    let corpus = corpus();
    assert!(
        corpus.exists(),
        "no corpus in {}: run scripts/corpus.sh",
        corpus.display()
    );
    let chosen = PROJECTS
        .into_iter()
        .filter(|(_, name)| only.split(',').any(|w| name.contains(w)));
    chosen
        .map(|(folder, name)| (corpus.join(folder), name.to_owned()))
        .collect()
}

fn corpus() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let corpus = std::env::var_os("ECAD_CORPUS").map_or(home.join(".cache/ecad-corpus"), PathBuf::from);
    corpus.join("kicad")
}

/// A copy of the project in the target folder, as KiCad may write next to its files.
fn copy_of(folder: &Path, name: &str) -> PathBuf {
    let to = Path::new(env!("CARGO_TARGET_TMPDIR")).join("pdf").join(name);
    std::fs::create_dir_all(&to).unwrap();
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_file() {
            let _ = std::fs::copy(&path, to.join(entry.file_name()));
        }
    }
    to
}

fn about(name: &str) -> About {
    About {
        title: name.to_owned(),
        creator: "test".to_owned(),
    }
}

fn program() -> Program {
    Program {
        vendor: "test".into(),
        name: "test".into(),
        version: "1".into(),
    }
}
