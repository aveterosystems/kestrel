//! Turns a path as written in a footprint into a file.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Where to look for models, and where to keep them once read.
#[derive(Clone, Debug, Default)]
pub struct Library {
    /// The folder of the project, for `${KIPRJMOD}` and paths that start from nowhere.
    pub project: PathBuf,
    /// Folders set by the user for names in paths, such as `KICAD10_3DMODEL_DIR`. These win over the environment.
    pub names: HashMap<String, PathBuf>,
    /// Models inside the board file.
    pub inside: HashMap<Arc<str>, Arc<[u8]>>,
    /// Models that are in no file yet, by their paths as written in the footprints. They win over files.
    pub made: HashMap<Arc<str>, Arc<[u8]>>,
    /// A folder outside the project that may be emptied at any time. Without one nothing is kept.
    pub cache: Option<PathBuf>,
}

/// Where a model is.
pub(super) enum Found {
    File(PathBuf),
    Inside(Arc<[u8]>),
}

impl Library {
    /// The bytes of the STEP file that a path as written in a footprint stands for.
    pub fn data(&self, path: &str) -> Result<Arc<[u8]>, String> {
        match self.find(path)? {
            Found::Inside(data) => Ok(data),
            Found::File(file) => Ok(std::fs::read(file).map_err(|e| e.to_string())?.into()),
        }
    }

    /// Finds what a path as written in a footprint stands for.
    pub(super) fn find(&self, path: &str) -> Result<Found, String> {
        if let Some(data) = self.made.get(path) {
            return Ok(Found::Inside(data.clone()));
        }
        for start in ["kicad-embed://", "kicad_embed://"] {
            if let Some(name) = path.strip_prefix(start) {
                let data = self.inside.get(name).cloned();
                let missing = || format!("{name} isn't in the board file.");
                return data.map(Found::Inside).ok_or_else(missing);
            }
        }
        let path = path.replace('\\', "/");
        let tries = self.places(&path)?;
        if let Some(file) = tries.iter().find_map(|file| step(file)) {
            return Ok(Found::File(file));
        }
        if tries.iter().any(|f| f.is_file()) {
            return Err("Only STEP models can be read.".into());
        }
        let name = path.rsplit(['/', ':', '}']).next().unwrap_or_default();
        Err(format!("{name} wasn't found."))
    }

    /// Where a file may be, the likeliest place first.
    fn places(&self, path: &str) -> Result<Vec<PathBuf>, String> {
        let named = path.strip_prefix("${").and_then(|p| p.split_once('}'));
        // Before version 5 a name could also stand in front with a colon.
        let named = named.or_else(|| path.strip_prefix(':').and_then(|p| p.split_once(':')));
        let Some((name, rest)) = named else {
            let plain = Path::new(path);
            let mut tries = vec![];
            if !plain.is_absolute() {
                tries.push(self.project.join(plain));
                tries.extend(self.kicads(plain));
            }
            tries.push(plain.to_owned());
            return Ok(tries);
        };
        let rest = rest.trim_start_matches('/');
        let mut tries = vec![];
        if name == "KIPRJMOD" {
            tries.push(self.project.join(rest));
        }
        tries.extend(self.names.get(name).map(|p| p.join(rest)));
        tries.extend(std::env::var_os(name).map(|p| Path::new(&p).join(rest)));
        if is_kicads(name) {
            tries.extend(self.kicads(Path::new(rest)));
        }
        if tries.is_empty() {
            return Err(format!("The path variable {name} isn't set."));
        }
        Ok(tries)
    }

    /// Where the models that come with KiCad may be. An old name may only be set under its new one.
    fn kicads(&self, rest: &Path) -> Vec<PathBuf> {
        let named = self.names.iter().filter(|(name, _)| is_kicads(name));
        let folders = named.map(|(_, folder)| folder.clone()).chain(installed());
        folders.map(|folder| folder.join(rest)).collect()
    }
}

/// The STEP file at a place. Old boards name a VRML file that newer libraries only have as STEP.
fn step(file: &Path) -> Option<PathBuf> {
    let is_step = |file: &PathBuf| {
        let end = file.extension().map(|e| e.to_string_lossy().to_lowercase());
        matches!(end.as_deref(), Some("step" | "stp")) && file.is_file()
    };
    let others = ["step", "stp", "STEP", "STP"].map(|kind| file.with_extension(kind));
    [file.to_owned()].into_iter().chain(others).find(is_step)
}

/// Where KiCad puts its models on each system.
fn installed() -> impl Iterator<Item = PathBuf> {
    let mut all: Vec<PathBuf> = vec![
        "/Applications/KiCad/KiCad.app/Contents/SharedSupport/3dmodels".into(),
        "/usr/share/kicad/3dmodels".into(),
        "/usr/local/share/kicad/3dmodels".into(),
        "/var/lib/flatpak/runtime/org.kicad.KiCad.Library.Packages3D/x86_64/stable/active/files/3dmodels".into(),
    ];
    if let Some(p) = std::env::var_os("ProgramFiles") {
        let versions = ["10.0", "9.0", "8.0"];
        all.extend(versions.map(|v| Path::new(&p).join("KiCad").join(v).join("share/kicad/3dmodels")));
    }
    all.into_iter().filter(|p| p.is_dir())
}

/// Whether a name stands for the models that come with KiCad: `KICAD10_3DMODEL_DIR` and what older versions called it.
fn is_kicads(name: &str) -> bool {
    name == "KISYS3DMOD" || name.starts_with("KICAD") && name.ends_with("_3DMODEL_DIR")
}
