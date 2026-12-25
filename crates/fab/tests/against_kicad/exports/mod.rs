//! What KiCad's own program makes of its demo and test boards, kept from one run to the next.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use ecad_fab::{File, Options, Program, Set};
use ecad_model::{Board, Layer, LayerKind, PadShape, Point};

pub mod gaps;

/// Its pads have sizes below zero, which KiCad makes 1 µm, and it takes minutes to compare.
const PASSED_OVER: &str = "VCU118";

pub struct Export {
    pub name: String,
    pub folder: PathBuf,
}

/// KiCad's own folders of demos and tests.
pub fn corpus() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let corpus = std::env::var_os("ECAD_CORPUS").map_or(home.join(".cache/ecad-corpus"), PathBuf::from);
    corpus.join("kicad")
}

/// Every board whose name holds one of the words in `BOARD`, such as `BOARD=cm5,video`.
pub fn all() -> Vec<Export> {
    let kicad = corpus();
    let mut boards = vec![];
    for folder in ["demos", "qa/data/pcbnew"] {
        find(&kicad.join(folder), &mut boards);
    }
    assert!(
        !boards.is_empty(),
        "no boards in {}: run scripts/corpus.sh",
        kicad.display()
    );
    let wanted = std::env::var("BOARD").unwrap_or_default();
    let mut out: Vec<Export> = vec![];
    for board in boards {
        let name = board.strip_prefix(&kicad).unwrap().with_extension("");
        let name = name.to_string_lossy().replace(['/', ' '], "_");
        if wanted.split(',').any(|w| name.contains(w)) && !name.contains(PASSED_OVER) {
            out.push(Export::of(&board, name));
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn find(folder: &Path, boards: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            find(&path, boards);
        } else if path.extension().is_some_and(|e| e == "kicad_pcb") {
            boards.push(path);
        }
    }
}

pub fn kicad_cli() -> PathBuf {
    let usual = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
    let found = if Path::new(usual).exists() { usual } else { "kicad-cli" };
    std::env::var_os("KICAD_CLI").map_or(found.into(), PathBuf::from)
}

impl Export {
    /// Lets KiCad make its files of a copy of the board, unless an earlier run did.
    fn of(board: &Path, name: String) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kicad-fab").join(&name);
        let out = Self { name, folder };
        if out.folder.join("done").exists() {
            return out;
        }
        std::fs::create_dir_all(out.folder.join("gerbers")).unwrap();
        std::fs::create_dir_all(out.folder.join("drill")).unwrap();
        std::fs::copy(board, out.board()).unwrap();
        for settings in ["kicad_pro", "kicad_dru"] {
            // Not every board has them.
            let _ = std::fs::copy(board.with_extension(settings), out.board().with_extension(settings));
        }
        out.run("gerbers", &["--no-protel-ext"], "gerbers/");
        out.run(
            "drill",
            &["--excellon-separate-th", "--excellon-oval-format", "route"],
            "drill/",
        );
        out.run("pos", &["--format", "csv", "--units", "mm"], "pos.csv");
        out.run("pos", &["--format", "ascii", "--units", "mm"], "pos.pos");
        std::fs::write(out.folder.join("done"), "").unwrap();
        out
    }

    /// Gerber files made with other settings, in a folder of their own.
    pub fn gerbers_with(&self, options: &[&str], folder: &str) {
        let to = self.folder.join(folder);
        if !to.exists() {
            std::fs::create_dir_all(&to).unwrap();
            self.run(
                "gerbers",
                &[&["--no-protel-ext"], options].concat(),
                &format!("{folder}/"),
            );
        }
    }

    /// Another file of KiCad's, made once. Nothing when KiCad cannot make it of this board.
    pub fn made(&self, what: &str, options: &[&str], to: &str) -> Option<PathBuf> {
        let path = self.folder.join(to);
        let tried = self.folder.join(format!("{to}.tried"));
        if !tried.exists() {
            self.run(what, options, to);
            std::fs::write(tried, "").unwrap();
        }
        path.exists().then_some(path)
    }

    /// KiCad cannot read some of its test boards, whose files are then missing.
    fn run(&self, what: &str, options: &[&str], to: &str) {
        // A slash at the end tells KiCad that it is a folder.
        let to = format!("{}/{to}", self.folder.display());
        let run = Command::new(kicad_cli())
            .args(["pcb", "export", what])
            .args(options)
            .arg("-o")
            .arg(to)
            .arg(self.board())
            .output()
            .expect("kicad-cli does not run");
        if !run.status.success() {
            println!("{}: KiCad makes no {what}", self.name);
        }
    }

    pub fn board(&self) -> PathBuf {
        self.folder.join("board.kicad_pcb")
    }

    pub fn gerber(&self, layer: &Layer) -> Option<String> {
        self.gerber_in("gerbers", layer)
    }

    /// KiCad names a file after what the user calls the layer.
    pub fn gerber_in(&self, folder: &str, layer: &Layer) -> Option<String> {
        let titled = layer.title.as_ref().map(|t| t.replace(['.', '/', '\\', ':'], "_"));
        let names = titled
            .into_iter()
            .chain([friendly(layer), layer.name.replace('.', "_")]);
        names
            .map(|n| self.folder.join(format!("{folder}/board-{n}.gbr")))
            .find_map(|p| std::fs::read_to_string(p).ok())
    }
}

/// The set KiCad makes of this board. Whether vias are tented is not in the board as read.
pub fn options(file: &str) -> Options {
    let program = Program {
        vendor: "Test".into(),
        name: "Test".into(),
        version: "1".into(),
    };
    let setup = file.split_once("(setup").map_or("", |(_, rest)| rest);
    let tenting = setup.split_once("(tenting").map_or("", |(_, rest)| rest);
    let tenting: String = tenting.chars().take(60).filter(|c| !c.is_whitespace()).collect();
    let open = tenting.starts_with("none") || file.contains("(viasonmask true)") || file.contains("(viasonmask yes)");
    Options {
        tent_top: !open && !tenting.starts_with("(frontno)"),
        tent_bottom: !open && !tenting.starts_with("(frontno)(backno)") && !tenting.starts_with("(frontyes)(backno)"),
        ..Options::new("board", program)
    }
}

/// Our files of a board. `OURS=<folder>` takes them from there instead of making them, such as those that the window
/// has made.
pub fn ours(export: &Export, board: &Board, options: &Options) -> Set {
    let Some(folder) = std::env::var_os("OURS") else {
        return ecad_fab::make(board, options);
    };
    let folder = Path::new(&folder).join(&export.name);
    let entries = std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
    let file = |entry: std::io::Result<std::fs::DirEntry>| {
        let path = entry.unwrap().path();
        File {
            name: path.file_name().unwrap().to_string_lossy().into_owned(),
            about: String::new(),
            contents: std::fs::read(path).unwrap(),
        }
    };
    Set {
        files: entries.map(file).collect(),
        findings: vec![],
    }
}

pub fn drill_origin(file: &str) -> Point {
    let rest = file.split_once("(aux_axis_origin ").map_or("0 0)", |(_, rest)| rest);
    let place = rest.split_once(')').unwrap().0;
    let (x, y) = place.split_once(' ').unwrap();
    Point::mm(x.parse().unwrap(), y.parse().unwrap())
}

/// The board with corners as 10.0.0 grows them: by the share of the new size, not by the margin.
/// 10.0.9 adds the margin, as this crate does (KiCad's issue 24327).
pub fn as_older(board: &Board, kind: LayerKind) -> Board {
    let mut out = board.clone();
    let limits = board.limits.clone();
    for part in Arc::make_mut(&mut out.footprints) {
        for pad in &mut Arc::make_mut(part).pads {
            let PadShape::RoundRect { ratio } = &mut pad.shape else {
                continue;
            };
            let short = pad.size.0.min(pad.size.1) as f64;
            let by = match kind {
                LayerKind::Mask => pad.mask_margin.unwrap_or(limits.mask_margin) as f64,
                _ => pad.paste_margin.unwrap_or(limits.paste_margin) as f64,
            };
            *ratio = ((short + 2.0 * by) * *ratio - by) / short;
        }
    }
    out
}

pub fn file_name(layer: &Layer) -> String {
    format!("board-{}.gbr", friendly(layer))
}

fn friendly(layer: &Layer) -> String {
    let long = [("SilkS", "Silkscreen"), ("CrtYd", "Courtyard"), ("Adhes", "Adhesive")];
    let short = match &*layer.name {
        "Dwgs.User" => "User_Drawings",
        "Cmts.User" => "User_Comments",
        "Eco1.User" => "User_Eco1",
        "Eco2.User" => "User_Eco2",
        name => name,
    };
    long.iter()
        .fold(short.replace('.', "_"), |n, (from, to)| n.replace(from, to))
}
