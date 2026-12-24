//! What KiCad's own program finds in its demo and test projects, kept for the next time.

// Each test has its own need of this.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};

use ecad_check::erc::Kind;
use ecad_kicad::KicadFolders;
use serde_json::{Value, json};

use crate::common::{Folder, corpus, files, program};

const KICAD: &str = "/Applications/KiCad/KiCad.app/Contents";

/// A copy of the projects, which KiCad may write beside, made when an answer is missing. The
/// corpus itself is never written to.
static COPY: LazyLock<Folder> = LazyLock::new(|| {
    let folder = Folder::new("projects");
    let heavy = ["step", "stp", "wrl", "stl", "pdf", "png", "jpg", "zip"];
    for part in PARTS {
        for path in files(&[corpus().join(part)], |_| true) {
            let is_heavy = path
                .extension()
                .is_some_and(|e| heavy.iter().any(|h| e.eq_ignore_ascii_case(h)));
            if !is_heavy {
                let to = folder.0.join(path.strip_prefix(corpus()).unwrap());
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::copy(path, to).unwrap();
            }
        }
    }
    folder
});

/// Settings of its own for KiCad, with the libraries it comes with.
static SETTINGS: LazyLock<Folder> = LazyLock::new(|| {
    let folder = Folder::new("settings");
    let own = folder.0.join("10.0");
    std::fs::create_dir_all(&own).unwrap();
    for table in ["sym-lib-table", "fp-lib-table"] {
        let from = Path::new(KICAD).join("SharedSupport/template").join(table);
        std::fs::copy(from, own.join(table)).unwrap();
    }
    folder
});

/// What KiCad was told to use, for our side of the comparison.
pub fn folders() -> KicadFolders {
    KicadFolders {
        settings: SETTINGS.0.join("10.0"),
        shared: Path::new(KICAD).join("SharedSupport"),
    }
}

pub const PARTS: [&str; 2] = ["demos", "qa/data/eeschema"];

/// Makes every check that a project may switch off an error, in the project file of a copied sheet.
fn switch_all_on(sheet: &Path) {
    let file = sheet.with_extension("kicad_pro");
    let text = std::fs::read(&file).unwrap_or_default();
    let mut project: Value = serde_json::from_slice(&text).unwrap_or(json!({}));
    for kind in Kind::ALL {
        project["erc"]["rule_severities"][kind.key()] = json!("error");
    }
    std::fs::write(file, project.to_string()).unwrap();
}

/// What the electrical checks of KiCad find, with the project's settings or with all of them on.
pub fn electrical(path: &Path, all_on: bool) -> Option<Value> {
    let prepare = |sheet: &Path| {
        if all_on {
            switch_all_on(sheet);
        }
    };
    let kind = if all_on { "erc-all-10.0.0" } else { "erc-10.0.0" };
    report(kind, path, &["sch", "erc"], prepare)
}

/// What KiCad finds on a board, with what differs from its schematic.
pub fn parity(board: &Path) -> Option<Value> {
    report("parity-10.0.0", board, &["pcb", "drc", "--schematic-parity"], |_| ())
}

/// KiCad's report on one file of the corpus. `kind` names the folder it is kept in, and `prepare`
/// may change the copy that KiCad reads.
fn report(kind: &str, path: &Path, arguments: &[&str], prepare: impl Fn(&Path)) -> Option<Value> {
    // One at a time: KiCad fails now and then when many start at once.
    static ONE: Mutex<()> = Mutex::new(());
    let name = path.strip_prefix(corpus()).unwrap();
    let kept = corpus().parent().unwrap().join(kind);
    let kept: PathBuf = kept.join(name.to_string_lossy().replace('/', "+") + ".json");
    if !kept.exists() {
        let asked = COPY.0.join(name);
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
        let project = asked.with_extension("kicad_pro");
        let before = std::fs::read(&project).ok();
        prepare(&asked);
        let mut command = Command::new(program());
        command.env("KICAD_CONFIG_HOME", &SETTINGS.0).args(arguments);
        command.args(["--format", "json", "--severity-all", "-o"]);
        command.arg(&kept).arg(&asked);
        // Only a crash gives no code, and the next try often works.
        (0..6).find_map(|_| command.output().unwrap().status.code());
        match before {
            Some(text) => std::fs::write(project, text).unwrap(),
            None => drop(std::fs::remove_file(project)),
        }
    }
    serde_json::from_slice(&std::fs::read(kept).ok()?).ok()
}
