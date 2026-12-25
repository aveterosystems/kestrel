//! What is kept on the user's own computer when the program hits a fault in itself. Nothing is ever sent from here.
//!
//! A fault in the program (a panic) writes a report, whether it ends the program or only some work in the background.
//! What the system stops without asking, such as a fault in a graphics driver, leaves none.

use std::{
    backtrace::Backtrace,
    fs, io,
    panic::{self, PanicHookInfo},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::NAME;

/// Where a problem can be told to the people who make the program.
pub(crate) const TELL_US: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");

/// More would only repeat the same fault.
const MOST: usize = 10;
/// The ending of a report the user has not been told of.
const UNTOLD: &str = "new.txt";

/// Writes a report of every fault from now on, after what is said of it anyway.
pub(crate) fn watch(folder: PathBuf) {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |fault| {
        before(fault);
        if let Err(e) = keep(&folder, &report(fault, &Backtrace::force_capture())) {
            eprintln!("Could not write a report of it: {e}");
        }
    }));
}

/// What to say at the start if there was a fault since the last one. It is only said once.
pub(crate) fn note(folder: &Path) -> Option<String> {
    let untold = reports(folder)
        .into_iter()
        .filter(|p| p.to_string_lossy().ends_with(UNTOLD));
    let told = untold.map(|path| fs::rename(&path, path.with_extension("").with_extension("txt")));
    // All of them have to be renamed, so this cannot stop at the first.
    (told.filter(Result::is_ok).count() > 0)
        .then(|| format!("{NAME} hit a fault last time. To tell us, choose Report a problem in the Help menu."))
}

/// The newest report, if there is one.
pub(crate) fn newest(folder: &Path) -> Option<PathBuf> {
    reports(folder).pop()
}

fn report(fault: &PanicHookInfo, way: &Backtrace) -> String {
    let words = fault.payload();
    let words = words.downcast_ref::<&str>().copied();
    let words = words.or_else(|| fault.payload().downcast_ref::<String>().map(String::as_str));
    let place = fault
        .location()
        .map_or_else(|| "an unknown place".into(), ToString::to_string);
    let thread = std::thread::current();
    format!(
        "{NAME} {} on {} ({}) hit a fault in itself.\n\
         Nothing was sent. Read this before you share it, as it can name files or things in your design.\n\n\
         What: {}\nWhere: {place}, in thread {}\n\n{way}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        words.unwrap_or("no words were given"),
        thread.name().unwrap_or("without a name"),
    )
}

/// Writes a report and removes the oldest ones.
fn keep(folder: &Path, report: &str) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    // Two threads can hit a fault at the same time, and names of the same length sort by it.
    fs::write(folder.join(format!("fault-{:020}.{UNTOLD}", now.as_nanos())), report)?;
    let all = reports(folder);
    for old in &all[..all.len().saturating_sub(MOST)] {
        fs::remove_file(old)?;
    }
    Ok(())
}

/// All reports, the newest last.
fn reports(folder: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
    let is_report = |p: &PathBuf| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with("fault-") && name.ends_with(".txt")
    };
    let mut all: Vec<_> = files.filter(is_report).collect();
    all.sort();
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ecad-app-faults-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn a_fault_is_told_of_once_and_its_report_stays() {
        let folder = folder("told");
        assert_eq!(note(&folder), None);
        assert_eq!(newest(&folder), None);
        keep(&folder, "first").unwrap();
        keep(&folder, "second").unwrap();
        assert!(note(&folder).is_some());
        assert_eq!(note(&folder), None);
        assert_eq!(fs::read_to_string(newest(&folder).unwrap()).unwrap(), "second");
        keep(&folder, "third").unwrap();
        assert_eq!(fs::read_to_string(newest(&folder).unwrap()).unwrap(), "third");
        assert!(note(&folder).is_some());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_the_newest_reports_are_kept_and_other_files_are_left_alone() {
        let folder = folder("many");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("mine.txt"), "").unwrap();
        for i in 0..MOST + 3 {
            keep(&folder, &i.to_string()).unwrap();
        }
        let kept = reports(&folder);
        assert_eq!(kept.len(), MOST);
        assert_eq!(fs::read_to_string(&kept[0]).unwrap(), "3");
        assert!(folder.join("mine.txt").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_report_says_what_happened_and_where() {
        let folder = folder("words");
        let before = panic::take_hook();
        watch(folder.clone());
        let part = 7;
        let caught = std::thread::spawn(move || panic!("part {part} is gone")).join();
        panic::set_hook(before);
        assert!(caught.is_err());
        // Other tests may hit a fault on purpose while this one listens.
        let texts: Vec<_> = reports(&folder)
            .iter()
            .map(|p| fs::read_to_string(p).unwrap())
            .collect();
        let text = texts.iter().find(|t| t.contains("What: part 7 is gone")).unwrap();
        assert!(text.contains("faults.rs:"));
        assert!(text.contains(env!("CARGO_PKG_VERSION")));
        fs::remove_dir_all(folder).unwrap();
    }
}
