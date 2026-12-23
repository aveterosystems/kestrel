//! Where the corpus is, and how to ask KiCad's own program.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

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

/// Runs `work` on every item with one thread per core.
pub fn each<T: Sync>(items: &[T], work: impl Fn(&T) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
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

/// Runs KiCad's own program. Says whether it was happy.
pub fn kicad(args: &[&str]) -> bool {
    let program = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
    let done = std::process::Command::new(program).args(args).output().unwrap();
    done.status.success()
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
