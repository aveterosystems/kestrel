//! Finding the file that `Sim.Library` names.
//!
//! Ported from KiCad: eeschema/sim/sim_lib_mgr.cpp, SIM_LIB_MGR::ResolveLibraryPath.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::path::{Path, PathBuf};

/// Where a project is, and what its path variables stand for.
#[derive(Clone, Debug, Default)]
pub struct Project {
    /// The folder of the project, which `${KIPRJMOD}` stands for and relative paths start from.
    pub folder: PathBuf,
    /// The symbols KiCad comes with, which `${KICAD9_SYMBOL_DIR}` and its kind stand for.
    pub shared_symbols: Option<PathBuf>,
}

impl Project {
    /// The file a library field names: with its variables filled in, as written when that is a
    /// file, then from the project, then from `SPICE_LIB_DIR`. The error says where it was looked
    /// for.
    pub fn library(&self, written: &str) -> Result<PathBuf, String> {
        let expanded = self.expand(written).replace('\\', "/");
        let path = Path::new(&expanded);
        if path.is_absolute() && path.exists() {
            return Ok(path.to_owned());
        }
        let in_project = self.folder.join(path);
        if in_project.exists() {
            return Ok(in_project);
        }
        if let Some(folder) = std::env::var_os("SPICE_LIB_DIR") {
            let in_spice = Path::new(&folder).join(path);
            if in_spice.exists() {
                return Ok(in_spice);
            }
        }
        Err(in_project.display().to_string())
    }

    /// Fills in `${NAME}` and `$(NAME)`. Names nobody knows stay as written.
    pub fn expand(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('$') {
            out.push_str(before);
            let inner = after.strip_prefix('{').and_then(|a| a.split_once('}'));
            let inner = inner.or_else(|| after.strip_prefix('(')?.split_once(')'));
            let known = inner.and_then(|(name, after)| Some((self.variable(name)?, after)));
            let (value, after) = known.unwrap_or(("$".into(), after));
            out.push_str(&value);
            rest = after;
        }
        out + rest
    }

    fn variable(&self, name: &str) -> Option<String> {
        if name == "KIPRJMOD" {
            return Some(self.folder.to_string_lossy().into_owned());
        }
        if let Ok(own) = std::env::var(name) {
            return Some(own);
        }
        // Each version of KiCad has its own name for this, and every version knows the others.
        let what = name
            .strip_prefix("KICAD")?
            .trim_start_matches(|c: char| c.is_ascii_digit());
        let symbols = self.shared_symbols.as_ref().filter(|_| what == "_SYMBOL_DIR")?;
        Some(symbols.to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_are_filled_in() {
        let project = Project {
            folder: "/project".into(),
            shared_symbols: Some("/shared/symbols".into()),
        };
        assert_eq!(project.expand("${KIPRJMOD}/a.lib"), "/project/a.lib");
        assert_eq!(project.expand("$(KICAD7_SYMBOL_DIR)/b.sp"), "/shared/symbols/b.sp");
        assert_eq!(project.expand("${NOBODY_KNOWS}/c"), "${NOBODY_KNOWS}/c");
        let missing = Path::new("/project").join("missing.lib").display().to_string();
        assert_eq!(project.library("missing.lib"), Err(missing));
    }
}
