//! Where the corpus is, and how to ask KiCad's own program.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use ecad_model::*;

pub fn corpus() -> PathBuf {
    let set = std::env::var_os("ECAD_CORPUS").map(PathBuf::from);
    set.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"))
        .join("kicad")
}

pub fn installed() -> PathBuf {
    "/Applications/KiCad/KiCad.app/Contents/SharedSupport".into()
}

/// Every file under `roots` that `wanted` accepts by its name, in a fixed order.
pub fn files(roots: &[PathBuf], wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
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

/// Runs `work` on every item with one thread per core, or `JOBS` threads on a busy machine.
pub fn each<T: Sync>(items: &[T], work: impl Fn(&T) + Sync) {
    let next = AtomicUsize::new(0);
    let jobs = std::env::var("JOBS").ok().and_then(|n| n.parse().ok());
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..jobs.unwrap_or(cores) {
            s.spawn(|| {
                while let Some(item) = items.get(next.fetch_add(1, Relaxed)) {
                    work(item);
                }
            });
        }
    });
}

pub fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// A temporary folder that goes when the test does.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Relaxed);
        let path = std::env::temp_dir().join(format!("ecad-kicad-{}-{n}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// KiCad's own program, whose place `$KICAD_CLI` can give.
pub fn program() -> PathBuf {
    let usual = || "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".into();
    std::env::var_os("KICAD_CLI").map_or_else(usual, PathBuf::from)
}

/// Runs KiCad's own program. Says whether it was happy.
pub fn kicad(args: &[&str]) -> bool {
    // An empty folder for its settings, as the fonts someone chose move texts.
    static SETTINGS: std::sync::LazyLock<PathBuf> = std::sync::LazyLock::new(|| {
        let path = std::env::temp_dir().join(format!("ecad-kicad-settings-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        path
    });
    let mut command = std::process::Command::new(program());
    command.env("KICAD_CONFIG_HOME", &*SETTINGS).args(args);
    // KiCad 10.0.0 crashes now and then, on `issue24044.kicad_sch` in most runs. Only a crash gives no code.
    let ended = (0..40).find_map(|_| command.output().unwrap().status.code());
    ended == Some(0)
}

/// A copy of a board in a folder of its own, with what KiCad reads beside it. The corpus is never written to.
pub fn copy_of(path: &Path) -> (Folder, PathBuf) {
    let folder = Folder::new("copy");
    let to = folder.0.join("a.x").with_extension(path.extension().unwrap());
    std::fs::copy(path, &to).unwrap();
    let project = path.with_extension("kicad_pro");
    if project.exists() {
        std::fs::copy(project, to.with_extension("kicad_pro")).unwrap();
    }
    (folder, to)
}

pub fn nm(mm: &str) -> i64 {
    (mm.parse::<f64>().unwrap() * 1e6).round() as i64
}

/// Texts with the ends of their strokes, from a drawing KiCad exported.
pub fn svg_texts(path: &Path) -> Vec<(String, Vec<Point>)> {
    let svg = std::fs::read_to_string(path).unwrap();
    let mut texts = Vec::new();
    for group in svg.split("<g class=\"stroked-text\"><desc>").skip(1) {
        let (text, rest) = group.split_once("</desc>").unwrap();
        let strokes = rest.split_once("</g>").map_or(rest, |(s, _)| s);
        let mut points = Vec::new();
        for path in strokes.split("d=\"").skip(1) {
            let path = path.split('"').next().unwrap();
            for p in path.split(['M', 'L', '\n']) {
                if let Some((x, y)) = p.trim().split_once([' ', ',']) {
                    points.push(Point::new(nm(x), nm(y)));
                }
            }
        }
        let text = text
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&amp;", "&");
        texts.push((text, points));
    }
    texts
}

/// How far strokes are from where a text of this place, size and alignment has them, in letters.
/// Letters do not fill their boxes, so half a letter is nothing.
pub fn off_by(strokes: &[Point], at: Point, angle: f64, style: &TextStyle) -> f64 {
    let turned = strokes.iter().map(|p| {
        let p = (*p - at).rotated(-angle);
        Point::new(if style.mirrored { -p.x } else { p.x }, p.y)
    });
    let r = Rect::around(turned);
    let (w, h) = (style.size.0 as f64, style.size.1 as f64);
    let across = match style.h {
        HAlign::Left => r.min.x,
        HAlign::Centre => (r.min.x + r.max.x) / 2,
        HAlign::Right => r.max.x,
    };
    let down = match style.v {
        VAlign::Top => r.min.y,
        VAlign::Middle => (r.min.y + r.max.y) / 2,
        VAlign::Bottom => r.max.y,
    };
    (across as f64 / w).abs().max((down as f64 / h).abs())
}

/// A copy of every file of the corpus that KiCad reads with a schematic, so that the corpus is never written to.
pub fn copied_sheets() -> (Folder, Vec<PathBuf>) {
    let folder = Folder::new("sheets");
    for part in ["demos", "qa/data"] {
        let from = corpus().join(part);
        let wanted = |n: &str| {
            [".kicad_sch", ".kicad_pro", ".kicad_sym", ".kicad_wks", "-lib-table"]
                .iter()
                .any(|e| n.ends_with(e))
        };
        for path in files(std::slice::from_ref(&from), wanted) {
            let to = folder.0.join(part).join(path.strip_prefix(&from).unwrap());
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(path, to).unwrap();
        }
    }
    let only = std::env::var("ONLY").unwrap_or_default();
    let sheets = files(std::slice::from_ref(&folder.0), |n| {
        n.ends_with(".kicad_sch") && n.contains(&only)
    });
    (folder, sheets)
}

/// A list without the layout KiCad gave it, as an editor would build it.
pub fn on_one_line(text: &str) -> String {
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
