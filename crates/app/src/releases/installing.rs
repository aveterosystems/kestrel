//! Putting a newer build in the place of this one: its package is downloaded and checked, what is in it is put beside
//! the program, and the two change places when the program quits.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use sha2::{Digest, Sha256};

use super::asking::{Package, curl, run};
use crate::{NAME, settings};

/// A newer program that waits beside the one that runs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Waiting {
    program: PathBuf,
}

impl Waiting {
    #[cfg(test)]
    pub(super) fn at(program: PathBuf) -> Self {
        Self { program }
    }

    /// Downloads a package and puts the program in it beside this one.
    pub(super) fn download(package: &Package) -> Result<Self, String> {
        let folder = settings::cache("update").ok_or("There is no folder to download to.")?;
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        // Two windows of the program would write the same files.
        let lock = fs::File::create(folder.join("lock")).map_err(|e| e.to_string())?;
        lock.try_lock()
            .map_err(|_| format!("Another {NAME} is updating already."))?;
        let file = folder.join(&package.name);
        let done = download(package, &file).and_then(|()| Self::unpack(&file));
        // It isn't needed again either way.
        let _ = fs::remove_file(&file);
        done
    }

    /// Puts the program in a package beside this one.
    pub(crate) fn unpack(package: &Path) -> Result<Self, String> {
        let waiting = Self { program: program()? };
        let new = waiting.beside("new");
        remove(&new).map_err(|e| e.to_string())?;
        let folder = package.with_extension("unpacked");
        remove(&folder).map_err(|e| e.to_string())?;
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let done = unpack(package, &folder, &new);
        let _ = remove(&folder);
        done?;
        match new.exists() {
            true => Ok(waiting),
            false => Err("The download has no program in it.".into()),
        }
    }

    /// Changes places with the program that runs, which goes on from where it is now.
    pub(crate) fn take_its_place(&self) -> io::Result<()> {
        let (new, old) = (self.beside("new"), self.beside("old"));
        if !new.exists() {
            // Another window was quicker.
            return Ok(());
        }
        remove(&old)?;
        fs::rename(&self.program, &old)?;
        if let Err(e) = fs::rename(&new, &self.program) {
            fs::rename(&old, &self.program)?;
            return Err(e);
        }
        // Windows keeps the file of a program that runs. It goes with the next update.
        let _ = remove(&old);
        Ok(())
    }

    pub(crate) fn program(&self) -> &Path {
        &self.program
    }

    /// A hidden name in the same folder, so that changing places is only a change of names.
    fn beside(&self, what: &str) -> PathBuf {
        let name = self.program.file_name().unwrap_or_default().to_string_lossy();
        self.program.with_file_name(format!(".{name}.{what}"))
    }
}

/// Gets the file, which has to be the one that GitHub was given.
fn download(package: &Package, to: &Path) -> Result<(), String> {
    let digest = package.digest.as_deref().and_then(|d| d.strip_prefix("sha256:"));
    let digest = digest.ok_or("GitHub gave no checksum for the download.")?;
    run(curl()
        .args(["--max-time", "1800", "--output"])
        .arg(to)
        .arg(&package.address))?;
    match sum(to).map_err(|e| e.to_string())? == digest {
        true => Ok(()),
        false => Err("The download is damaged.".into()),
    }
}

fn sum(file: &Path) -> io::Result<String> {
    let mut sum = Sha256::new();
    sum.update(fs::read(file)?);
    Ok(sum.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Where this program was when it was first asked for. Linux names another place once an update has replaced it.
static FILE: LazyLock<Option<PathBuf>> = LazyLock::new(|| std::env::current_exe().ok());

/// Keeps in mind where this program is, before another window can replace it.
pub(super) fn remember_the_place() {
    LazyLock::force(&FILE);
}

/// What an update replaces: the whole of an app on a Mac, and only the program elsewhere.
fn program() -> Result<PathBuf, String> {
    let file = FILE.clone().ok_or("The program couldn't be found.")?;
    if cfg!(not(target_os = "macos")) {
        return Ok(file);
    }
    let app = file
        .ancestors()
        .find(|path| path.extension().is_some_and(|e| e == "app"));
    let app = app.ok_or("Only an app can be updated.")?;
    // macOS runs an app from a copy that can't be changed until the user has moved it.
    match app.components().any(|part| part.as_os_str() == "AppTranslocation") || app.starts_with("/Volumes") {
        true => Err(format!("Move {NAME} to Applications first.")),
        false => Ok(app.to_owned()),
    }
}

#[cfg(target_os = "macos")]
fn unpack(package: &Path, folder: &Path, new: &Path) -> Result<(), String> {
    use std::process::Command;
    let quietly = ["-quiet", "-nobrowse", "-readonly", "-mountpoint"];
    run(Command::new("hdiutil")
        .arg("attach")
        .args(quietly)
        .arg(folder)
        .arg(package))?;
    let copied = run(Command::new("ditto").arg(folder.join(format!("{NAME}.app"))).arg(new));
    let _ = run(Command::new("hdiutil").args(["detach", "-quiet", "-force"]).arg(folder));
    copied.map(drop)
}

#[cfg(not(target_os = "macos"))]
fn unpack(package: &Path, folder: &Path, new: &Path) -> Result<(), String> {
    let mut tar = std::process::Command::new(tar());
    run(tar.arg("-xf").arg(package).arg("-C").arg(folder))?;
    let inside = match cfg!(windows) {
        true => folder.join(NAME).join(format!("{NAME}.exe")),
        false => folder.join(NAME).join("bin").join(crate::file_name()),
    };
    fs::copy(inside, new).map(drop).map_err(|e| e.to_string())
}

/// The one that comes with Windows reads zip files, which another in the path may not.
#[cfg(not(target_os = "macos"))]
fn tar() -> PathBuf {
    let windows = std::env::var_os("SystemRoot").filter(|_| cfg!(windows));
    windows.map_or("tar".into(), |folder| {
        Path::new(&folder).join("System32").join("tar.exe")
    })
}

/// Removes a file or a folder, if there is one.
fn remove(path: &Path) -> io::Result<()> {
    let done = match path.is_dir() {
        true => fs::remove_dir_all(path),
        false => fs::remove_file(path),
    };
    done.or_else(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            Ok(())
        } else {
            Err(e)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program in a folder of its own.
    fn installed(name: &str) -> Waiting {
        let folder = std::env::temp_dir().join(format!("ecad-installing-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let program = folder.join("program");
        fs::write(&program, "old").unwrap();
        Waiting { program }
    }

    #[test]
    fn the_newer_one_takes_the_place_of_the_program() {
        let waiting = installed("newer");
        fs::write(waiting.beside("new"), "new").unwrap();
        waiting.take_its_place().unwrap();
        assert_eq!(fs::read(waiting.program()).unwrap(), b"new");
        let folder = waiting.program.parent().unwrap();
        assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
        // Another window quits after it.
        waiting.take_its_place().unwrap();
        assert_eq!(fs::read(waiting.program()).unwrap(), b"new");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_download_that_is_not_what_github_was_given_is_refused() {
        let file = installed("sum").program;
        // Worked out with `sha256sum`.
        let old = "cba06b5736faf67e54b07b561eae94395e774c517a7d910a54369e1263ccfbd4";
        assert_eq!(sum(&file).unwrap(), old);
        let mut package = Package {
            name: "x".into(),
            address: "https://x".into(),
            digest: None,
        };
        assert!(download(&package, &file).unwrap_err().contains("no checksum"));
        package.digest = Some("md5:1".into());
        assert!(download(&package, &file).unwrap_err().contains("no checksum"));
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }
}
