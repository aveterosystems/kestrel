//! The board and its parts as a STEP model, made by `ecad-solids` beside the other files.

use ecad_fab::{File, Finding, FindingKind, Options, Progress};
use ecad_model::Board;
use ecad_render::three::Library;
use ecad_solids::Choice;

use crate::{NAME, workspace::Workspace};

/// Everything the STEP file needs, as it was when it was asked for.
pub(crate) struct StepFile {
    board: Board,
    choice: Choice,
    library: Library,
}

impl StepFile {
    /// How many steps of progress it takes.
    pub(crate) fn steps(&self) -> usize {
        ecad_solids::steps(&self.board, &self.choice)
    }

    /// The file, and what is not in it as it was meant. `None` when it was stopped.
    pub(crate) fn make(&self, progress: &Progress) -> Option<(File, Vec<Finding>)> {
        let made = ecad_solids::step(&self.board, &self.choice, &self.library, progress)?;
        let file = File {
            name: format!("{}.step", self.choice.name),
            about: "3D model".to_owned(),
            contents: made.text.into_bytes(),
        };
        let note = |what: String| Finding {
            kind: FindingKind::Note,
            what,
            layer: None,
            at: None,
        };
        Some((file, made.notes.into_iter().map(note).collect()))
    }
}

impl Workspace {
    /// The STEP file of the board as it is now, if it is asked for. `options` are those of the other files, whose origin
    /// it shares.
    pub(super) fn step_file(&self, board: &Board, options: &Options) -> Option<StepFile> {
        let choices = &self.settings.export;
        choices.step.then(|| StepFile {
            board: board.clone(),
            choice: Choice {
                copper: choices.step_copper,
                silk: choices.step_silk,
                parts: choices.step_parts,
                origin: options.origin,
                name: ecad_fab::safe_name(&self.design.name),
                program: NAME.to_owned(),
            },
            library: self.design.library.clone(),
        })
    }
}
