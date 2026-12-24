//! The net classes of a project, for nets that its board does not have yet.

use std::path::Path;

use ecad_model::NetClass;
use serde_json::Value;

use super::Project;

pub struct NetClasses(pub(super) Project);

impl NetClasses {
    /// Reads the project file next to a board. Every net is in the default class if there is none, and also when it
    /// cannot be read, which [`load_board`](crate::load_board) notes.
    pub fn read(board: &Path) -> Self {
        let project = Project::read(&board.with_extension("kicad_pro"));
        Self(project.ok().flatten().unwrap_or_else(|| Project::new(&Value::Null)))
    }

    /// The class of a net. One in several gets a class made of them, as on a board.
    pub fn of(&mut self, net: &str) -> NetClass {
        let at = self.0.class_of(net) as usize;
        self.0.classes[at].clone()
    }
}
