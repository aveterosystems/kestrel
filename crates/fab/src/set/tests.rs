use std::fs;
use std::path::Path;
use std::process::Command;

use super::*;
use crate::Program;

/// A folder that goes when the test does.
struct Temporary(PathBuf);

impl Temporary {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ecad-fab-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn file(name: &str, contents: &str) -> File {
    File {
        name: name.into(),
        about: String::new(),
        contents: contents.into(),
    }
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let mut names: Vec<_> = entries.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn a_folder_is_made_and_later_brought_up_to_date() {
    let root = Temporary::new("folder");
    let folder = root.0.join("deep/fab");
    assert!(
        folder::write(&folder, &[file("a.gbr", "1"), file("b.gbr", "1")], &Progress::default())
            .unwrap()
            .is_empty()
    );
    fs::write(folder.join("notes.txt"), "mine").unwrap();
    let others = folder::write(&folder, &[file("a.gbr", "2"), file("c.gbr", "2")], &Progress::default()).unwrap();
    assert_eq!(others, ["b.gbr"]);
    assert_eq!(names(&folder), ["a.gbr", "b.gbr", "c.gbr", "notes.txt"]);
    assert_eq!(fs::read_to_string(folder.join("a.gbr")).unwrap(), "2");
    assert_eq!(names(&root.0.join("deep")), ["fab"]);
}

#[test]
fn a_failure_leaves_the_folder_as_it_was() {
    let root = Temporary::new("failure");
    fs::write(root.0.join("a.gbr"), "old").unwrap();
    // The second file has a name no folder can hold, and the third cannot be moved into place.
    assert!(
        folder::write(
            &root.0,
            &[file("a.gbr", "new"), file("no/such", "new")],
            &Progress::default()
        )
        .is_err()
    );
    let blocked = root.0.join("draft");
    fs::create_dir_all(blocked.join("old")).unwrap();
    fs::write(blocked.join("a.gbr"), "new").unwrap();
    assert!(folder::swap(&root.0, &blocked, &blocked.join("old"), &["a.gbr", "gone.gbr"]).is_err());
    fs::remove_dir_all(blocked).unwrap();
    assert_eq!(names(&root.0), ["a.gbr"]);
    assert_eq!(fs::read_to_string(root.0.join("a.gbr")).unwrap(), "old");
}

#[test]
fn other_programs_can_open_the_zip_file() {
    let root = Temporary::new("zip");
    let path = root.0.join("set.zip");
    let long = "X1Y1D01*\n".repeat(10_000);
    zip::write(
        &path,
        &[file("Амп-F_Cu.gbr", &long), file("empty.drl", "")],
        &Progress::default(),
    )
    .unwrap();
    assert!(fs::metadata(&path).unwrap().len() < 1000);
    assert_eq!(names(&root.0), ["set.zip"]);

    let out = root.0.join("out");
    let mut open = if cfg!(windows) {
        // `Expand-Archive` can fail and still report success, so this asks the library below it.
        let script = "$ErrorActionPreference = 'Stop'; \
            [void][Reflection.Assembly]::LoadWithPartialName('System.IO.Compression.FileSystem'); \
            [IO.Compression.ZipFile]::ExtractToDirectory($env:ZIP_FILE, $env:ZIP_OUT)";
        let mut open = Command::new("powershell");
        open.args(["-NoProfile", "-Command", script]);
        open.env("ZIP_FILE", &path).env("ZIP_OUT", &out);
        open
    } else {
        let mut open = Command::new("unzip");
        open.arg("-q").arg(&path).arg("-d").arg(&out);
        open
    };
    let opened = open.output().unwrap();
    assert!(opened.status.success(), "{}", String::from_utf8_lossy(&opened.stderr));
    assert_eq!(names(&out), ["empty.drl", "Амп-F_Cu.gbr"]);
    assert_eq!(fs::read_to_string(out.join("empty.drl")).unwrap(), "");
    assert_eq!(fs::read_to_string(out.join("Амп-F_Cu.gbr")).unwrap(), long);
}

#[test]
fn an_empty_board_still_gives_a_set_and_says_what_is_missing() {
    let program = Program {
        vendor: "V".into(),
        name: "N".into(),
        version: "1".into(),
    };
    let mut options = Options::new("empty", program);
    options.not_read.push("2 barcodes".into());
    let set = make(&Board::default(), &options);
    let names: Vec<_> = set.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names[..3], ["empty-job.gbrjob", "empty-PTH.drl", "empty-PTH-map.gbr"]);
    assert_eq!(set.findings[0].to_string(), "Left out: 2 barcodes");
    assert!(set.findings.iter().any(|f| f.kind == FindingKind::NoOutline));
}

#[test]
fn only_what_was_asked_for_is_in_the_set() {
    let program = Program {
        vendor: "V".into(),
        name: "N".into(),
        version: "1".into(),
    };
    let mut options = Options::new("some", program);
    options.contents = crate::Contents {
        board: false,
        positions: false,
        parts: true,
        ..crate::Contents::NONE
    };
    let progress = Progress::default();
    let set = make_watched(&Board::default(), &options, &progress).unwrap();
    assert_eq!(
        set.files.iter().map(|f| &*f.name).collect::<Vec<_>>(),
        ["some-parts.csv"]
    );
    assert!(set.findings.is_empty() && progress.fraction() == 1.0);
    options.contents = crate::Contents::ALL;
    let progress = Progress::default();
    progress.stop();
    assert!(make_watched(&Board::default(), &options, &progress).is_none());
}

#[test]
fn what_is_stopped_while_it_is_written_leaves_nothing() {
    let root = Temporary::new("stopped");
    let progress = Progress::default();
    progress.stop();
    fs::write(root.0.join("a.gbr"), "old").unwrap();
    for target in [
        Target::Folder(root.0.clone()),
        Target::Folder(root.0.join("new")),
        Target::Zip(root.0.join("set.zip")),
    ] {
        let set = Set {
            files: vec![file("a.gbr", "new")],
            findings: vec![],
        };
        let error = write(set, &target, &progress).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }
    assert_eq!(names(&root.0), ["a.gbr"]);
    assert_eq!(fs::read_to_string(root.0.join("a.gbr")).unwrap(), "old");
}

#[test]
fn files_of_an_earlier_export_are_known_again() {
    let root = Temporary::new("earlier");
    let set = Set {
        files: vec![file("a.gbr", "1"), file("b.csv", "1")],
        findings: vec![],
    };
    for target in [Target::Folder(root.0.clone()), Target::Zip(root.0.join("set.zip"))] {
        assert!(strangers(&set, &target, &Sums::new()).is_empty());
        let sums = write(set.clone(), &target, &Progress::default()).unwrap().sums;
        assert!(strangers(&set, &target, &sums).is_empty());
        assert!(!strangers(&set, &target, &Sums::new()).is_empty());
        for name in ["b.csv", "set.zip"] {
            fs::write(root.0.join(name), "by hand").unwrap();
        }
        assert_eq!(strangers(&set, &target, &sums).len(), 1);
        fs::remove_file(root.0.join("set.zip")).unwrap();
    }
}
