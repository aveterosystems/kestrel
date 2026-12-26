//! Which titled parts of the panels are folded.

use crate::layout::Layout;

/// Those that begin folded: what few designs need, and what can be read later.
const SHUT: [&str; 14] = [
    "3D model",
    "Back drilling",
    "Cables",
    "Copper by layer",
    "Fabrication",
    "Heatsinks",
    "Library",
    "Matching parts",
    "Measured",
    "Method",
    "More choices",
    "Outer copper",
    "Protection",
    "Rules",
];

impl Layout {
    pub(crate) fn is_section_shut(&self, name: &str) -> bool {
        self.sections.get(name).copied().unwrap_or(SHUT.contains(&name))
    }

    /// Folds a section, or opens it again.
    pub(crate) fn toggle_section(&mut self, name: &str) {
        let shut = !self.is_section_shut(name);
        if shut == SHUT.contains(&name) {
            self.sections.remove(name);
        } else {
            self.sections.insert(name.to_owned(), shut);
        }
    }
}
