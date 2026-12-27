//! Which models an agent offers. It says so before anything is asked.

use std::path::Path;

use super::{claude, codex};
use crate::Kind;

/// A model that can be chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// What the program knows it by. `DEFAULT` for the one it takes by itself.
    pub value: String,
    /// "Opus 5.5".
    pub name: String,
    /// How much effort it can take, from the least on: "low" and so on.
    pub efforts: Vec<String>,
}

/// What the first model of each list is known by, which is up to the program.
pub const DEFAULT: &str = "default";

/// The models of the account, without the older ones. This waits for the program, which is asked nothing and sent
/// nothing of a design.
pub fn models(kind: Kind, program: &Path) -> Result<Vec<Model>, String> {
    let found = match kind {
        Kind::Claude => claude::models::models(program),
        Kind::Codex => codex::models::models(program),
    };
    found.ok_or_else(|| "Couldn't find out which models there are.".to_owned())
}
