//! The design with more or fewer copper layers, worked out away from the interface.

use std::sync::Arc;

use ecad_edit::{History, Relayered};
use ecad_model::Board;
use ecad_render::Scene;

use crate::design::{Design, board_file::BoardFile, facts::Facts, join::with_nets};

/// The board with other copper layers, ready to take the place of the one that is open.
pub(crate) struct OtherLayers {
    pub history: History,
    pub design: Design,
}

impl Design {
    /// Gives the board other copper layers, as one step after those of `history`. Fails with a reason for the user.
    pub(crate) fn relayered(
        &self,
        mut history: History,
        plan: &Relayered,
        name: &'static str,
    ) -> Result<OtherLayers, String> {
        let file = self
            .file
            .as_ref()
            .ok_or("The example project can't be changed this way.")?;
        let file = file.relayered(history.board(), plan)?;
        let before = history.board();
        let mut board = file.board().clone();
        // Those in the project file may be older.
        board.net_settings = before.net_settings.clone();
        board.settle_classes();
        let mut board = with_nets(board, &self.schematic, &self.nets);
        board.spans = plan.spans(before).into();
        board.signal_checks = before.signal_checks.clone();
        board.test_points = before.test_points.clone();
        board.via_rules = before.via_rules.clone();
        board.net_routing = before.net_routing.clone();
        board.custom_rules = before.custom_rules.clone();
        history.replace(board, name);
        Ok(self.with_file(history, Arc::new(file)))
    }

    /// The design with a board that belongs to another file than the one it has now, after steps back or forward.
    pub(crate) fn with_file(&self, history: History, file: Arc<BoardFile>) -> OtherLayers {
        let board = history.board().clone();
        let design = Self {
            facts: Arc::new(Facts::new(&board, &self.schematic, &self.nets)),
            scene: Arc::new(Scene::build(&self.fitted(&board))),
            demands: Arc::new(file.demands(&self.demands)),
            board,
            file: Some(file),
            ..self.clone()
        };
        OtherLayers { history, design }
    }
}

/// Whether the project has rules of its own that name inner layers. They stay as they are, and may mean others now.
pub(crate) fn rules_name_layers(board: &Board) -> bool {
    let rules = board.custom_rules.as_deref().unwrap_or_default();
    let mut names = rules.split(|c: char| !c.is_ascii_alphanumeric() && c != '.');
    names.any(|word| word.starts_with("In") && word.ends_with(".Cu"))
}
