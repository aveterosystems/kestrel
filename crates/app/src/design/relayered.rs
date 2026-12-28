//! The design with more or fewer copper layers, worked out away from the interface.

use std::sync::Arc;

use ecad_actions::Layered;
use ecad_edit::{History, Relayered};
use ecad_model::Board;
use ecad_render::Scene;

use crate::design::{Design, board_file::BoardFile, demands::Demands, facts::Facts, join::with_nets};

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
        let old = self
            .file
            .as_ref()
            .ok_or("The example project can't be changed this way.")?;
        let before = history.board();
        let file = old.relayered(before, plan)?;
        // Nets that are only on the schematic aren't among those of the board.
        let board = plan.completed(before, file.board().clone());
        let mut board = with_nets(board, &self.schematic, &self.nets);
        board.check_settings = file.checks_from(old, before)?;
        // No layer has got other copper.
        let is_filled = history.is_filled();
        history.replace(board, is_filled, name);
        Ok(self.with_file(history, Arc::new(file)))
    }

    /// The design with the board of a draft that has got other copper layers. What is worked out from the board is
    /// still that of this one.
    pub(crate) fn with_layered(&self, layered: &Layered) -> Self {
        let file = self
            .file
            .as_ref()
            .map(|file| file.read_again(layered.file.loaded.clone()));
        let demands = Demands {
            board: Ok(layered.settings.clone()),
            ..(*self.demands).clone()
        };
        Self {
            file: file.map(Arc::new),
            demands: Arc::new(demands),
            ..self.clone()
        }
    }

    /// The design with the board that another one has, in one step. Its schematic stays as it is.
    pub(crate) fn with_board_of(&self, other: &Self, mut history: History, name: &'static str) -> OtherLayers {
        history.replace(other.board.clone(), true, name);
        let board = history.board().clone();
        let design = Self {
            // The user may look at another variant by now.
            scene: match self.variant() == other.variant() {
                true => other.scene.clone(),
                false => Arc::new(Scene::build(&self.fitted(&board))),
            },
            // The other one may have sheets that this one doesn't.
            facts: Arc::new(Facts::new(&board, &self.schematic, &self.nets)),
            demands: other.demands.clone(),
            file: other.file.clone(),
            has_board: true,
            board,
            ..self.clone()
        };
        OtherLayers { history, design }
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
