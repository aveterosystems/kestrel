use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::files::of_project;
use super::git::git;
use super::*;

/// A folder of its own, which goes away with the test.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("ecad-versions-{}-{number}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.0.join(name)).ok()
    }

    fn board(&self) -> PathBuf {
        self.0.join("amp.kicad_pcb")
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.0, args).unwrap()
    }

    fn subjects(&self) -> Vec<String> {
        revisions(&self.board()).into_iter().map(|r| r.subject).collect()
    }

    /// What git says of files that are not as they were committed.
    fn open(&self) -> String {
        self.git(&["status", "--porcelain", "--untracked-files=all"])
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_what_belongs_to_the_project_counts() {
    let files = [
        "amp.kicad_pcb",
        "amp.kicad_prl",
        "amp.kestrel",
        "amp.simulation.json",
        "sheets/power.kicad_sch",
        "lib.pretty/R 1.kicad_mod",
        "models/R 1.STEP",
        "fp-lib-table",
        "README.md",
        "firmware/main.c",
        "amp-backups/amp.kicad_sch",
        "_autosave-amp.kicad_sch",
        "~amp.kicad_pcb.lck",
        // Another project in the same folder, and one in a folder of its own.
        "psu.kicad_pro",
        "psu.kicad_pcb",
        "psu.kicad_sch",
        "test-jig/jig.kicad_pro",
        "test-jig/power.kicad_sch",
    ];
    let own = of_project("amp", files.map(str::to_owned));
    let wanted = [
        "amp.kestrel",
        "amp.kicad_pcb",
        "amp.simulation.json",
        "fp-lib-table",
        "lib.pretty/R 1.kicad_mod",
        "models/R 1.STEP",
        "sheets/power.kicad_sch",
    ];
    assert_eq!(own.into_iter().collect::<Vec<_>>(), wanted);
}

#[test]
fn the_first_version_starts_a_repository() {
    let folder = Folder::new();
    folder.write("amp.kicad_pcb", "one");
    folder.write("notes.txt", "mine");
    assert_eq!(home(&folder.board()), Ok(Home::Nowhere));
    assert!(revisions(&folder.board()).is_empty());
    let id = keep(&folder.board(), "First").unwrap().unwrap();
    assert!(matches!(home(&folder.board()), Ok(Home::Branch(_))));
    let kept = revisions(&folder.board());
    assert_eq!((kept.len(), &kept[0].id, &*kept[0].subject), (1, &id, "First"));
    assert_eq!(kept[0].date.len(), "2026-12-24 14:32".len());
    assert!(!kept[0].author.is_empty());
    // Nothing else came along, and nothing new makes no version.
    assert_eq!(folder.open(), "?? notes.txt\n");
    assert_eq!(has_changed(&folder.board()), Ok(false));
    assert_eq!(keep(&folder.board(), "Again"), Ok(None));
}

#[test]
fn a_new_model_alone_makes_a_version() {
    let folder = Folder::new();
    folder.write("amp.kicad_pcb", "one");
    keep(&folder.board(), "First").unwrap().unwrap();
    folder.write("models/R 1.STEP", "one");
    keep(&folder.board(), "Model").unwrap().unwrap();
    assert_eq!(folder.subjects(), ["Model", "First"]);
}

#[test]
fn what_the_user_has_staged_stays_staged() {
    let folder = Folder::new();
    folder.write("amp.kicad_pcb", "one");
    folder.write("main.c", "one");
    folder.git(&["init", "--quiet"]);
    folder.git(&["add", "main.c"]);
    keep(&folder.board(), "-m \"quoted\"\n\nMore of it").unwrap().unwrap();
    assert_eq!(folder.subjects(), ["-m \"quoted\""]);
    assert_eq!(folder.open(), "A  main.c\n");
    // A name that would be a pattern, one with a space, and a sheet that is gone.
    folder.write("lib.pretty/R [1] *.kicad_mod", "x");
    folder.write("old.kicad_sch", "x");
    keep(&folder.board(), "Second").unwrap().unwrap();
    fs::remove_file(folder.0.join("old.kicad_sch")).unwrap();
    keep(&folder.board(), "Third").unwrap().unwrap();
    assert_eq!(folder.open(), "A  main.c\n");
    let there = folder.git(&["ls-tree", "-r", "--name-only", "HEAD"]);
    assert_eq!(there, "amp.kicad_pcb\nlib.pretty/R [1] *.kicad_mod\n");
}

#[test]
fn a_version_comes_back_and_nothing_is_lost() {
    let folder = Folder::new();
    folder.write("amp.kicad_pcb", "one");
    folder.write("old.kicad_sch", "sheet");
    keep(&folder.board(), "First").unwrap();
    fs::remove_file(folder.0.join("old.kicad_sch")).unwrap();
    folder.write("amp.kicad_pcb", "two");
    folder.write("new.kicad_sch", "sheet");
    keep(&folder.board(), "Second").unwrap();
    // Changed since, and never saved as a version.
    folder.write("amp.kicad_pcb", "three");
    folder.write("main.c", "code");
    folder.git(&["add", "main.c"]);
    let first = revisions(&folder.board()).pop().unwrap();
    assert_eq!(bring_back(&folder.board(), &first), Ok(true));
    assert_eq!(folder.read("amp.kicad_pcb").unwrap(), "one");
    assert_eq!(folder.read("old.kicad_sch").unwrap(), "sheet");
    assert_eq!(folder.read("new.kicad_sch"), None);
    assert_eq!(folder.open(), "A  main.c\n");
    let wanted = ["Bring back “First”", "Before bringing back “First”", "Second", "First"];
    assert_eq!(folder.subjects(), wanted);
    // And it can be taken back.
    let before = revisions(&folder.board()).remove(1);
    assert_eq!(bring_back(&folder.board(), &before), Ok(true));
    assert_eq!(folder.read("amp.kicad_pcb").unwrap(), "three");
    assert!(folder.read("new.kicad_sch").is_some() && folder.read("old.kicad_sch").is_none());
    // The one it already is changes nothing.
    let now = revisions(&folder.board()).remove(0);
    assert_eq!(bring_back(&folder.board(), &now), Ok(false));
    assert_eq!(folder.subjects().len(), 5);
}

#[test]
fn a_project_in_a_folder_of_a_repository_keeps_to_its_folder() {
    let folder = Folder::new();
    folder.git(&["init", "--quiet"]);
    folder.write("hardware/amp/amp.kicad_pcb", "one");
    folder.write("hardware/psu/psu.kicad_pcb", "one");
    let board = folder.0.join("hardware/amp/amp.kicad_pcb");
    keep(&board, "Amp").unwrap().unwrap();
    assert_eq!(folder.open(), "?? hardware/psu/psu.kicad_pcb\n");
    assert!(revisions(&folder.0.join("hardware/psu/psu.kicad_pcb")).is_empty());
    let into = Folder::new();
    folder.write("hardware/amp/amp.kicad_pcb", "two");
    let copy = copy_at(&board, &revisions(&board)[0].id, &into.0).unwrap();
    assert_eq!(fs::read_to_string(copy).unwrap(), "one");
}

#[test]
fn what_cannot_be_kept_is_refused_with_a_reason() {
    let folder = Folder::new();
    folder.write("amp.kicad_pcb", "one");
    keep(&folder.board(), "First").unwrap();
    let first = revisions(&folder.board()).remove(0);
    folder.git(&["checkout", "--quiet", "--detach"]);
    folder.write("amp.kicad_pcb", "two");
    assert_eq!(home(&folder.board()), Ok(Home::Detached));
    let why = "Git isn't on a branch. Check one out first.";
    assert_eq!(keep(&folder.board(), "Second"), Err(why.to_owned()));
    assert_eq!(bring_back(&folder.board(), &first), Err(why.to_owned()));
    assert_eq!(folder.read("amp.kicad_pcb").unwrap(), "two");
    // One that git is told to leave alone.
    let ignored = Folder::new();
    ignored.git(&["init", "--quiet"]);
    ignored.write(".gitignore", "*.kicad_pcb\n");
    ignored.write("amp.kicad_pcb", "one");
    assert!(
        keep(&ignored.board(), "First")
            .unwrap_err()
            .starts_with("Git ignores this project.")
    );
}

/// A hook of the user's own may refuse a commit, and then everything is as before.
#[cfg(unix)]
#[test]
fn a_version_that_git_refuses_to_bring_back_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new();
    folder.write("amp.kicad_pcb", "one");
    keep(&folder.board(), "First").unwrap();
    folder.write("amp.kicad_pcb", "two");
    keep(&folder.board(), "Second").unwrap();
    let first = revisions(&folder.board()).pop().unwrap();
    let hooks = folder.0.join(".git/hooks");
    folder.git(&["config", "core.hooksPath", &hooks.to_string_lossy()]);
    folder.write(".git/hooks/pre-commit", "#!/bin/sh\necho 'Not today.' >&2\nexit 1\n");
    fs::set_permissions(hooks.join("pre-commit"), fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(bring_back(&folder.board(), &first), Err("Git: Not today.".to_owned()));
    assert_eq!(folder.read("amp.kicad_pcb").unwrap(), "two");
    assert_eq!(folder.open(), "");
}
