//! Finding the KiCad that is installed here, for its libraries and the user's own.

use std::path::{Path, PathBuf};

use crate::KicadFolders;

impl KicadFolders {
    /// `None` when there is no KiCad in any of the usual places. Without tables of the user's own,
    /// those a new KiCad starts with stand in for them.
    pub fn installed() -> Option<Self> {
        let shared = shared().find(|folder| folder.join("symbols").is_dir())?;
        let own = own().and_then(|folder| newest(&folder));
        Some(Self {
            settings: own.unwrap_or_else(|| shared.join("template")),
            shared,
        })
    }
}

/// Where the libraries that come with KiCad may be.
fn shared() -> impl Iterator<Item = PathBuf> {
    let fixed = [
        "/Applications/KiCad/KiCad.app/Contents/SharedSupport",
        "/usr/share/kicad",
        "/usr/local/share/kicad",
    ];
    let program_files = std::env::var_os("ProgramFiles").map(|p| Path::new(&p).join("KiCad"));
    let versions = program_files.into_iter().flat_map(|kicad| {
        let versions = ["10.0", "9.0", "8.0"];
        versions.map(|version| kicad.join(version).join("share/kicad"))
    });
    fixed.into_iter().map(PathBuf::from).chain(versions)
}

/// The folder that has the user's settings for each version of KiCad.
fn own() -> Option<PathBuf> {
    let folder = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(chosen) = folder("KICAD_CONFIG_HOME") {
        return Some(chosen);
    }
    let base = if cfg!(target_os = "macos") {
        folder("HOME")?.join("Library/Preferences")
    } else if cfg!(windows) {
        folder("APPDATA")?
    } else {
        folder("XDG_CONFIG_HOME").or_else(|| Some(folder("HOME")?.join(".config")))?
    };
    Some(base.join("kicad"))
}

/// The settings of the newest version that has tables of libraries. Versions still in development,
/// such as 10.99, are only taken when there is no other.
fn newest(folder: &Path) -> Option<PathBuf> {
    let version = |path: &Path| {
        let (major, minor) = path.file_name()?.to_str()?.split_once('.')?;
        let (major, minor): (u32, u32) = (major.parse().ok()?, minor.parse().ok()?);
        Some((minor != 99, major, minor))
    };
    let folders = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()));
    let with_tables = folders.filter(|path| path.join("sym-lib-table").is_file());
    let known = with_tables.filter_map(|path| Some((version(&path)?, path)));
    known.max().map(|(_, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_released_version_with_tables_is_taken() {
        let folder = std::env::temp_dir().join(format!("ecad-installed-{}", std::process::id()));
        for (version, has_table) in [
            ("9.0", true),
            ("10.0", true),
            ("10.99", true),
            ("11.0", false),
            ("x", true),
        ] {
            let own = folder.join(version);
            std::fs::create_dir_all(&own).unwrap();
            if has_table {
                std::fs::write(own.join("sym-lib-table"), "(sym_lib_table)").unwrap();
            }
        }
        assert_eq!(newest(&folder), Some(folder.join("10.0")));
        for version in ["9.0", "10.0"] {
            std::fs::remove_dir_all(folder.join(version)).unwrap();
        }
        assert_eq!(newest(&folder), Some(folder.join("10.99")));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(newest(&folder), None);
    }
}
