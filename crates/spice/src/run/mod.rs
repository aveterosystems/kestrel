//! Running ngspice on a netlist and reading what it found.
//!
//! ngspice runs as its own program in batch mode, `ngspice -b -r results.raw circuit.cir`, so
//! that a fault in it can't take the window down. [`run`] waits for it; call it away from the
//! interface thread.
//!
//! - `analysis`: the four analyses and the SPICE commands for them.
//! - `settings`: each setting of an analysis as it is typed.
//! - `raw`: reading the results file.

mod analysis;
mod raw;
mod settings;

use std::path::{Path, PathBuf};
use std::process::Command;

pub use analysis::{Analysis, Scale};
pub use settings::Setting;

/// What one analysis found: the scale, such as time or frequency, and every vector against it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Results {
    /// Such as `Transient Analysis`.
    pub plot: String,
    pub scale: Vector,
    pub vectors: Vec<Vector>,
}

/// One saved quantity, such as `v(/out)` or `i(v1)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vector {
    pub name: String,
    /// As ngspice names it: `voltage`, `current`, `time` or `frequency`.
    pub unit: String,
    pub values: Vec<f64>,
    /// Empty unless the analysis is AC.
    pub imaginary: Vec<f64>,
}

impl Vector {
    /// The size of the value at `at`, in dB for AC.
    pub fn decibels(&self, at: usize) -> f64 {
        20.0 * self.magnitude(at).log10()
    }

    /// The size of the value at `at`.
    pub fn magnitude(&self, at: usize) -> f64 {
        self.values[at].hypot(self.imaginary.get(at).copied().unwrap_or(0.0))
    }

    /// The phase of the value at `at`, in degrees.
    pub fn phase(&self, at: usize) -> f64 {
        self.imaginary
            .get(at)
            .copied()
            .unwrap_or(0.0)
            .atan2(self.values[at])
            .to_degrees()
    }
}

impl Results {
    /// The vector of that name, ignoring case as ngspice does.
    pub fn vector(&self, name: &str) -> Option<&Vector> {
        self.vectors.iter().find(|v| v.name.eq_ignore_ascii_case(name))
    }
}

/// What to tell the user when ngspice isn't found.
pub const NO_NGSPICE: &str = if cfg!(target_os = "macos") {
    "ngspice isn't installed. Install it with Homebrew: brew install ngspice."
} else if cfg!(target_os = "windows") {
    "ngspice isn't installed. Get it from ngspice.sourceforge.io and add it to the path."
} else {
    "ngspice isn't installed. Install the ngspice package of your system."
};

/// Where ngspice is: on the path, or where Homebrew puts it, which apps opened from the Finder
/// don't have on their path.
pub fn ngspice() -> Option<PathBuf> {
    let name = if cfg!(windows) { "ngspice.exe" } else { "ngspice" };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut places: Vec<PathBuf> = std::env::split_paths(&path).collect();
    places.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    places.into_iter().map(|p| p.join(name)).find(|p| p.is_file())
}

/// Runs ngspice on a netlist that holds one analysis, in `folder`, which it may write in.
pub fn run(netlist: &str, folder: &Path) -> Result<Results, String> {
    let ngspice = ngspice().ok_or(NO_NGSPICE)?;
    std::fs::create_dir_all(folder).map_err(|e| format!("Couldn't make {}: {e}", folder.display()))?;
    let (circuit, results) = (folder.join("circuit.cir"), folder.join("results.raw"));
    let _ = std::fs::remove_file(&results);
    // KiCad starts ngspice in its LTspice and PSpice compatible mode, which changes how models read.
    std::fs::write(folder.join(".spiceinit"), "set ngbehavior=ltpsa\n").map_err(|e| e.to_string())?;
    std::fs::write(&circuit, netlist).map_err(|e| format!("Couldn't write the netlist: {e}"))?;
    // shortcut: no time limit and no way to stop it, add both once circuits take long.
    let output = Command::new(ngspice)
        .current_dir(folder)
        .args(["-b", "-r", "results.raw", "circuit.cir"])
        .output()
        .map_err(|e| format!("Couldn't start ngspice: {e}"))?;
    let said = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    match std::fs::read(&results) {
        Ok(bytes) if !bytes.is_empty() => raw::read(&bytes),
        _ => Err(failure(&said)),
    }
}

/// The lines of ngspice's output that say what went wrong.
fn failure(said: &str) -> String {
    let wrong: Vec<&str> = said
        .lines()
        .map(str::trim)
        .filter(|l| l.to_lowercase().contains("error") || l.starts_with("singular") || l.contains("not found"))
        .collect();
    match wrong.is_empty() {
        true => "ngspice found no answer.".into(),
        false => format!("ngspice stopped: {}", wrong.join(" ")),
    }
}
