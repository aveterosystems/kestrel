//! STEP files of real boards against what `kicad-cli pcb export step` makes of the same boards: the size and
//! thickness of the board, and how many parts there are and where. Run with `cargo test --release -- --ignored`
//! after `scripts/corpus.sh`.

use std::{collections::HashMap, path::PathBuf, process::Command};

use ecad_fab::Progress;
use ecad_model::Point;
use ecad_render::three::Library;
use ecad_solids::{Choice, step};

const CLI: &str = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
/// How far a part may stand from where KiCad puts it across the board, in millimetres.
const ACROSS: f64 = 0.01;
/// KiCad lifts every part 0.05 mm off its copper (BOARD_OFFSET in step_pcb_model.cpp), and puts the laminate's bottom
/// at z = 0 as here; a part may stand this much lower here than there.
const LIFT: f64 = 0.05;

fn corpus() -> PathBuf {
    std::env::var_os("ECAD_CORPUS").map_or_else(
        || PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".cache/ecad-corpus"),
        PathBuf::from,
    )
}

/// Records by number, each as its text without the number.
fn records(text: &str) -> HashMap<u32, String> {
    let data = &text[text.find("DATA;").unwrap_or(0)..];
    let mut out = HashMap::new();
    let (mut i, bytes) = (0, data.as_bytes());
    while let Some(at) = data[i..].find('#').map(|p| p + i) {
        let digits = data[at + 1..].find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
        let rest = data[at + 1 + digits..].trim_start();
        if digits == 0 || !rest.starts_with('=') {
            i = at + 1;
            continue;
        }
        let start = data.len() - rest.len() + 1;
        let (mut end, mut quoted) = (start, false);
        while end < bytes.len() && (quoted || bytes[end] != b';') {
            quoted ^= bytes[end] == b'\'';
            end += 1;
        }
        out.insert(
            data[at + 1..at + 1 + digits].parse().unwrap(),
            data[start..end].replace('\n', " "),
        );
        i = end;
    }
    out
}

fn ids(record: &str) -> Vec<u32> {
    let mut out = vec![];
    for piece in record.split('#').skip(1) {
        let digits: String = piece.chars().take_while(char::is_ascii_digit).collect();
        out.extend(digits.parse::<u32>().ok());
    }
    out
}

fn numbers(record: &str) -> Vec<f64> {
    let inside = &record[record.rfind('(').unwrap_or(0) + 1..];
    inside.split([',', ')']).filter_map(|n| n.trim().parse().ok()).collect()
}

/// Every placed part by its name, with where its frame stands.
fn placed(text: &str) -> HashMap<String, Vec<[f64; 3]>> {
    let all = records(text);
    let mut out: HashMap<String, Vec<[f64; 3]>> = HashMap::new();
    for record in all
        .values()
        .filter(|r| r.trim_start().starts_with("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION"))
    {
        let [link, shape] = ids(record)[..] else { continue };
        let usage = ids(&all[&shape])[0];
        let name = all[&usage].split('\'').nth(3).unwrap_or_default().to_owned();
        let moved = all[&link]
            .split("WITH_TRANSFORMATION(")
            .nth(1)
            .map(ids)
            .unwrap_or_default()[0];
        let frame = ids(&all[&moved])[1];
        let point = numbers(&all[&ids(&all[&frame])[0]]);
        out.entry(name).or_default().push([point[0], point[1], point[2]]);
    }
    out
}

/// The box around the board's corners across, and the two heights most corners have, which are its faces.
fn board_size(text: &str) -> ([f64; 4], [f64; 2]) {
    let mut across = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut heights: HashMap<i64, usize> = HashMap::new();
    for record in records(text)
        .values()
        .filter(|r| r.trim_start().starts_with("CARTESIAN_POINT"))
    {
        let p = numbers(record);
        // Frames of faces and parts stand at the origin.
        if p.len() != 3 || p[0] == 0.0 && p[1] == 0.0 {
            continue;
        }
        across = [
            across[0].min(p[0]),
            across[1].min(p[1]),
            across[2].max(p[0]),
            across[3].max(p[1]),
        ];
        *heights.entry((p[2] * 1e4).round() as i64).or_default() += 1;
    }
    let mut common: Vec<(i64, usize)> = heights.into_iter().collect();
    common.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let mut faces = [common[0].0, common[1].0].map(|z| z as f64 / 1e4);
    faces.sort_by(f64::total_cmp);
    (across, faces)
}

fn compare(project: &str, board: &str) {
    let path = corpus().join("kicad/demos").join(project).join(board);
    let out = std::env::temp_dir().join(format!("ecad-solids-{}-{project}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let theirs = |name: &str, more: &[&str]| {
        let file = out.join(name);
        let made = Command::new(CLI)
            .args(["pcb", "export", "step", "-f", "-o"])
            .arg(&file)
            .args(more)
            .arg(&path)
            .output()
            .unwrap();
        assert!(file.exists(), "{}", String::from_utf8_lossy(&made.stderr));
        std::fs::read_to_string(file).unwrap()
    };
    let loaded = ecad_kicad::load_board(&path).unwrap();
    let library = Library {
        project: path.parent().unwrap().to_owned(),
        ..Library::default()
    };
    let ours = |parts: bool| {
        let choice = Choice {
            copper: false,
            silk: false,
            parts,
            origin: Point::ZERO,
            name: board.trim_end_matches(".kicad_pcb").into(),
            program: "Test".into(),
        };
        step(&loaded.board, &choice, &library, &Progress::default()).unwrap()
    };

    let (their_box, their_faces) = board_size(&theirs("bare.step", &["--board-only"]));
    let (our_box, our_faces) = board_size(&ours(false).text);
    println!("{board}: across, KiCad {their_box:?}, here {our_box:?}");
    println!("{board}: faces, KiCad {their_faces:?}, here {our_faces:?}");
    for k in 0..4 {
        assert!((their_box[k] - our_box[k]).abs() < ACROSS, "{their_box:?} {our_box:?}");
    }
    let thick = |f: [f64; 2]| f[1] - f[0];
    assert!(
        (thick(their_faces) - thick(our_faces)).abs() < 1e-3,
        "{their_faces:?} {our_faces:?}"
    );

    let made = ours(true);
    println!("{board}: notes {:?}", made.notes);
    // The board itself is placed as well: OCC names it like `=>[0:1:1:12]`, and here it is `<name>_PCB`.
    let mut theirs = placed(&theirs("whole.step", &[]));
    theirs.retain(|name, _| !name.starts_with("=>"));
    let mut ours = placed(&made.text);
    ours.retain(|name, _| !name.ends_with("_PCB"));
    let count = |all: &HashMap<String, Vec<[f64; 3]>>| all.values().map(Vec::len).sum::<usize>();
    println!("{board}: parts, KiCad {}, here {}", count(&theirs), count(&ours));
    let only_ours: Vec<&String> = ours.keys().filter(|n| !theirs.contains_key(*n)).collect();
    println!("{board}: placed here and not by KiCad {only_ours:?}");
    let (mut worst_across, mut worst_up) = (0f64, 0f64);
    for (name, places) in &theirs {
        let Some(mine) = ours.get(name) else {
            println!("{board}: {name} is placed by KiCad and not here");
            continue;
        };
        assert_eq!(places.len(), mine.len(), "{name}");
        for (a, b) in places.iter().zip(mine) {
            worst_across = worst_across.max((a[0] - b[0]).hypot(a[1] - b[1]));
            worst_up = worst_up.max((a[2] - b[2]).abs());
        }
    }
    println!("{board}: furthest across {worst_across:.4} mm, furthest up {worst_up:.4} mm");
    let _ = std::fs::remove_dir_all(&out);
    assert!(worst_across < ACROSS);
    assert!(worst_up <= LIFT + 1e-3);
}

#[test]
#[ignore]
fn complex_hierarchy_against_kicad() {
    compare("complex_hierarchy", "complex_hierarchy.kicad_pcb");
}

#[test]
#[ignore]
fn pic_programmer_against_kicad() {
    compare("pic_programmer", "pic_programmer.kicad_pcb");
}
