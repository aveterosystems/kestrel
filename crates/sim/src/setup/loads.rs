//! What feeds a board, what draws from it and which parts get warm: the part of a setup that is kept with the steps on
//! the board, so that it can be undone with them.

use serde::{Deserialize, Serialize};

use super::{Basis, Load, PartHeat, Setup, Supply};

/// The supplies, loads and warm parts of a [`Setup`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Loads {
    pub sources: Vec<Supply>,
    pub loads: Vec<Load>,
    pub parts: Vec<PartHeat>,
}

impl Loads {
    /// Reads what [`text`](Self::text) has made. Anything else counts as nothing.
    pub fn read(text: Option<&str>) -> Self {
        text.and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default()
    }

    /// For a board to keep. `None` when there are none.
    pub fn text(&self) -> Option<String> {
        // Plain numbers and strings under string keys: there is nothing here that can fail.
        (!self.is_empty()).then(|| serde_json::to_string(self).ok()).flatten()
    }

    pub fn is_empty(&self) -> bool {
        self.sources.is_empty() && self.loads.is_empty() && self.parts.is_empty()
    }
}

impl Setup {
    pub fn loads(&self) -> Loads {
        Loads {
            sources: self.sources.clone(),
            loads: self.loads.clone(),
            parts: self.parts.clone(),
        }
    }

    /// Takes these in place of those it has.
    pub fn set_loads(&mut self, loads: Loads) {
        (self.sources, self.loads, self.parts) = (loads.sources, loads.loads, loads.parts);
    }

    /// Forgets where its figures are from, which changes no answer.
    pub fn forget_bases(&mut self) {
        self.sources.iter_mut().for_each(|s| s.basis = Basis::default());
        self.loads.iter_mut().for_each(|l| l.basis = Basis::default());
        self.parts.iter_mut().for_each(|p| p.basis = Basis::default());
    }
}
