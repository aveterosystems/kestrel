//! Holds the boards of earlier trials against KiCad's checks and what their circuits need, one line for each, so that
//! two versions of the assistant can be compared on the same briefs. It asks no agent.
//!
//! `scripts/assistant-trials.sh` makes the boards and calls this. By hand, for folders it made:
//! `TRY_SCORED=<folder>,<folder> cargo test --release -p ecad-app trial::score::boards -- --ignored --nocapture`
//!
//! What stands after `===` in a brief is what is known of a good answer:
//!
//! - `pads <footprint> <library:footprint>`: a footprint with this in its name has the pads of the one in KiCad's
//!   library, which is known to be right

use std::{
    fmt::Write,
    path::{Path, PathBuf},
    process::Command,
};

use ecad_actions::needs::needs_of;
use ecad_kicad::{load_board, load_footprint, load_schematic};
use ecad_model::{Board, Footprint, Layer, Nm, Point, to_mm};
use ecad_needs::judge;
use serde_json::Value;

const KICAD: &str = "/Applications/KiCad/KiCad.app/Contents";
/// Pads of a footprint that lie further than this from where they belong are wrong.
const PAD_OFF: Nm = 100_000;

/// What came of one brief. A line of figures, in the order of [`Score::HEAD`].
#[derive(Default)]
struct Score {
    seconds: f64,
    dollars: f64,
    calls: usize,
    refused: usize,
    /// `None` if no board was saved.
    board: Option<Judged>,
}

#[derive(Default)]
struct Judged {
    errors: Vec<String>,
    warnings: usize,
    open: usize,
    circuit: Vec<String>,
    needs: (usize, usize),
    /// Footprints with pads in the wrong place, and how far off.
    wrong_pads: Vec<String>,
}

#[test]
#[ignore = "needs KiCad and the boards of a trial"]
fn boards() {
    let folders = std::env::var("TRY_SCORED").expect("TRY_SCORED is not set");
    println!("{}", Score::HEAD);
    for folder in folders.split(',').map(Path::new) {
        let mut runs: Vec<PathBuf> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        runs.retain(|run| run.join("log.txt").exists());
        runs.sort();
        let all: Vec<Score> = runs.iter().map(|run| score(run)).collect();
        for (run, score) in runs.iter().zip(&all) {
            println!(
                "{}\t{score}",
                run.strip_prefix(folder.parent().unwrap()).unwrap().display()
            );
        }
        println!("{}", sum(folder, &all));
    }
}

fn score(run: &Path) -> Score {
    let mut score = spent(&std::fs::read_to_string(run.join("log.txt")).unwrap());
    let board = run.join("board/board.kicad_pcb");
    let known = std::fs::read_to_string(run.join("brief.txt")).unwrap();
    score.board = board
        .exists()
        .then(|| judged(&board, known.split_once("\n===\n").map_or("", |(_, known)| known)));
    score
}

/// From the table that a trial ends with.
fn spent(log: &str) -> Score {
    let mut score = Score::default();
    for line in log.lines() {
        let cells: Vec<&str> = line.split('\t').collect();
        let figure = |at: usize| {
            cells
                .get(at)
                .and_then(|cell| cell.parse::<f64>().ok())
                .unwrap_or_default()
        };
        match cells[0] {
            "run" => score.seconds += figure(1),
            "model" => score.dollars += figure(6),
            "tool" => {
                score.calls += figure(2) as usize;
                score.refused += figure(3) as usize;
            }
            _ => {}
        }
    }
    score
}

fn judged(file: &Path, known: &str) -> Judged {
    let board = load_board(file).unwrap().board;
    let schematic = file.with_extension("kicad_sch");
    let needs = needs_of(&board, &load_schematic(&schematic).unwrap().schematic);
    let met = judge(&board, &needs);
    let with_limit = || met.iter().filter_map(|one| one.met);
    let drc = kicad_says(&["pcb", "drc"], file);
    let erc = kicad_says(&["sch", "erc"], &schematic);
    let of = |list: &Value, severity: &str| -> Vec<String> {
        let all = list
            .as_array()
            .into_iter()
            .flatten()
            .filter(|one| one["severity"] == severity);
        all.map(|one| one["type"].as_str().unwrap_or_default().to_owned())
            .collect()
    };
    let sheets = erc["sheets"].as_array().into_iter().flatten();
    Judged {
        errors: of(&drc["violations"], "error"),
        warnings: of(&drc["violations"], "warning").len(),
        open: drc["unconnected_items"].as_array().map_or(0, Vec::len),
        circuit: sheets.flat_map(|sheet| of(&sheet["violations"], "error")).collect(),
        needs: (with_limit().filter(|met| *met).count(), with_limit().count()),
        wrong_pads: known
            .lines()
            .filter_map(|line| line.strip_prefix("pads ")?.split_once(' '))
            .flat_map(|(name, right)| wrong_pads(&board, name, right))
            .collect(),
    }
}

/// What KiCad's own checks say of a file.
fn kicad_says(check: &[&str; 2], file: &Path) -> Value {
    let report = file.with_file_name(format!("{}.json", check[1]));
    let mut ask = Command::new(format!("{KICAD}/MacOS/kicad-cli"));
    ask.args(check)
        .args(["--format", "json", "--severity-all", "-o"])
        .arg(&report)
        .arg(file);
    let done = ask.output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    serde_json::from_slice(&std::fs::read(&report).unwrap()).unwrap()
}

/// The footprints on a board with this in their name whose pads aren't those of the one in KiCad's library.
fn wrong_pads(board: &Board, name: &str, right: &str) -> Vec<String> {
    let (library, right) = right.trim().split_once(':').expect("a library and a name");
    let file = format!("{KICAD}/SharedSupport/footprints/{library}.pretty/{right}.kicad_mod");
    let layers: &[Layer] = &board.layers;
    let right = load_footprint(Path::new(&file), layers).unwrap().footprint;
    let named = board
        .footprints
        .iter()
        .filter(|footprint| footprint.library.contains(name));
    named
        .filter_map(|footprint| {
            let off = pads_off(footprint, &right);
            let says = off.map_or("pads missing".to_owned(), |off| format!("{:.2} mm off", to_mm(off)));
            off.is_none_or(|off| off > PAD_OFF)
                .then(|| format!("{} {says}", footprint.reference()))
        })
        .collect()
}

/// The furthest that a pad lies from the same one of the other footprint, wherever the origins are, and turned by any
/// quarter. `None` if the numbers of their pads differ.
fn pads_off(one: &Footprint, other: &Footprint) -> Option<Nm> {
    let numbered = |footprint: &Footprint| {
        let mut pads: Vec<_> = footprint.pads.iter().filter(|pad| !pad.number.is_empty()).collect();
        pads.sort_by(|a, b| a.number.cmp(&b.number));
        // Those with one number, such as a grid below a chip, may be cut up in another way.
        let alone = |pad: &&ecad_model::Pad| footprint.pads.iter().filter(|p| p.number == pad.number).count() == 1;
        pads.into_iter()
            .filter(alone)
            .map(|pad| (pad.number.clone(), pad.at))
            .collect::<Vec<_>>()
    };
    let (ours, theirs) = (numbered(one), numbered(other));
    if ours.is_empty() || !ours.iter().map(|pad| &pad.0).eq(theirs.iter().map(|pad| &pad.0)) {
        return None;
    }
    let middle = |pads: &[(_, Point)]| {
        let mean = |of: fn(&Point) -> Nm| pads.iter().map(|pad| of(&pad.1)).sum::<Nm>() / pads.len() as Nm;
        Point::new(mean(|at| at.x), mean(|at| at.y))
    };
    let (our_middle, their_middle) = (middle(&ours), middle(&theirs));
    let off = |turned: fn(Nm, Nm) -> (Nm, Nm)| {
        let pairs = ours.iter().zip(&theirs);
        let far = pairs.map(|((_, a), (_, b))| {
            let (x, y) = turned(a.x - our_middle.x, a.y - our_middle.y);
            (x - (b.x - their_middle.x))
                .abs()
                .max((y - (b.y - their_middle.y)).abs())
        });
        far.max().unwrap_or_default()
    };
    [
        off(|x, y| (x, y)),
        off(|x, y| (y, -x)),
        off(|x, y| (-x, -y)),
        off(|x, y| (-y, x)),
    ]
    .into_iter()
    .min()
}

/// The runs of one folder in a line: how many gave a board without errors or open ends, and the means of the rest.
fn sum(folder: &Path, all: &[Score]) -> String {
    let count = all.len().max(1) as f64;
    let mean = |of: fn(&Score) -> f64| all.iter().map(of).sum::<f64>() / count;
    let boards = || all.iter().filter_map(|score| score.board.as_ref());
    let clean = boards()
        .filter(|board| board.errors.is_empty() && board.circuit.is_empty() && board.open == 0)
        .count();
    let (met, of) = boards().fold((0, 0), |(met, of), board| (met + board.needs.0, of + board.needs.1));
    format!(
        "= {}: {clean} of {} without errors or open ends, {:.0} s, ${:.2}, {:.0} calls, {:.1} refused, {met}/{of} needs, \
         {} with wrong pads",
        folder.display(),
        all.len(),
        mean(|score| score.seconds),
        mean(|score| score.dollars),
        mean(|score| score.calls as f64),
        mean(|score| score.refused as f64),
        boards().filter(|board| !board.wrong_pads.is_empty()).count(),
    )
}

impl Score {
    const HEAD: &str =
        "run\tseconds\tdollars\tcalls\trefused\terrors\twarnings\topen\tcircuit errors\tneeds\twrong pads";
}

impl std::fmt::Display for Score {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:.0}\t{:.2}\t{}\t{}\t",
            self.seconds, self.dollars, self.calls, self.refused
        )?;
        let Some(board) = &self.board else {
            return f.write_str("no board");
        };
        let mut errors = board.errors.len().to_string();
        let mut kinds = board.errors.clone();
        kinds.sort();
        kinds.dedup();
        if !kinds.is_empty() {
            let _ = write!(errors, " ({})", kinds.join(", "));
        }
        let (met, of) = board.needs;
        let (circuit, wrong) = (board.circuit.len(), board.wrong_pads.join(", "));
        write!(
            f,
            "{errors}\t{}\t{}\t{circuit}\t{met}/{of}\t{wrong}",
            board.warnings, board.open
        )
    }
}

#[test]
fn the_table_of_a_trial_is_added_up() {
    let log = "tool said\nrun\tseconds\nrun\t61.5\nmodel\tname\tinput\toutput\tcache_read\tcache_write\tdollars\n\
        model\ta\t6\t9\t1\t1\t0.5\nmodel\tb\t6\t9\t1\t1\t1.25\ntool\tname\tcalls\tfailed\tseconds\n\
        tool\tx\t3\t1\t0.1\ntool\ty\t2\t0\t0.1\n";
    let score = spent(log);
    assert_eq!(
        (score.seconds, score.dollars, score.calls, score.refused),
        (61.5, 1.75, 5, 1)
    );
}

#[test]
fn pads_are_held_against_the_right_ones_wherever_the_origin_is() {
    let at = |pads: &[(&str, f64, f64)]| {
        let pads = pads
            .iter()
            .map(|(number, x, y)| format!("(pad \"{number}\" smd rect (at {x} {y}) (size 0.4 0.4) (layers \"F.Cu\"))"));
        let text = format!("(footprint \"X\" (layer \"F.Cu\") {})", pads.collect::<String>());
        let read = ecad_kicad::parse_footprint(text.into_bytes(), Path::new("X.kicad_mod"), &Board::default().layers);
        read.unwrap().footprint
    };
    let right = at(&[("1", 0.0, 0.0), ("2", 2.0, 0.0), ("3", 2.0, 1.0)]);
    let turned = at(&[("1", 5.0, 5.0), ("2", 5.0, 7.0), ("3", 4.0, 7.0)]);
    assert!(pads_off(&turned, &right).unwrap() <= 1);
    let wide = at(&[("1", 0.0, 0.0), ("2", 2.6, 0.0), ("3", 2.6, 1.0)]);
    assert!(pads_off(&wide, &right).unwrap() > PAD_OFF);
    assert_eq!(pads_off(&at(&[("1", 0.0, 0.0)]), &right), None);
}
