//! A manufacturing panel of the board, made by `ecad-panel` beside the other files: a KiCad board and project of its
//! own. The board itself is never changed.

use std::{path::PathBuf, sync::Arc};

use ecad_fab::{File, Finding, FindingKind};
use ecad_model::{Board, mm};
use ecad_panel::{Joins, Layout};
use serde::{Deserialize, Serialize};

use crate::{design::board_file::BoardFile, workspace::Workspace};

/// How the panel is made, as the user chose. Lengths are in millimetres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PanelChoices {
    pub rows: u32,
    pub columns: u32,
    pub spacing: f64,
    /// None at zero.
    pub rail: f64,
    pub fiducials: bool,
    pub tooling_holes: bool,
    /// V-score lines between copies that touch, rather than tabs with mouse bites.
    pub scored: bool,
}

impl Default for PanelChoices {
    fn default() -> Self {
        let usual = Layout::default();
        Self {
            rows: usual.rows,
            columns: usual.columns,
            spacing: ecad_model::to_mm(usual.spacing),
            rail: ecad_model::to_mm(usual.rail),
            fiducials: usual.fiducials,
            tooling_holes: usual.tooling_holes,
            scored: usual.joins == Joins::VScore,
        }
    }
}

impl PanelChoices {
    fn layout(&self) -> Layout {
        Layout {
            rows: self.rows,
            columns: self.columns,
            spacing: mm(self.spacing),
            rail: mm(self.rail),
            fiducials: self.fiducials,
            tooling_holes: self.tooling_holes,
            joins: if self.scored { Joins::VScore } else { Joins::MouseBites },
        }
    }
}

/// Everything the panel needs, as it was when it was asked for.
pub(crate) struct PanelFiles {
    file: Arc<BoardFile>,
    board: Board,
    /// The board's project file, whose rules the panel takes.
    project: PathBuf,
    layout: Layout,
    name: String,
}

impl PanelFiles {
    /// The panel's board and project files, and what to know about them, or why there are none.
    pub(crate) fn make(&self) -> Result<(Vec<File>, Vec<Finding>), String> {
        let text = self.file.text(&self.board)?;
        let made =
            ecad_panel::panel(&text, &self.board, &self.layout).map_err(|why| format!("No panel was made. {why}"))?;
        let mut notes = made.notes;
        let name = format!("{}-panel", self.name);
        let mut files = vec![File {
            name: format!("{name}.kicad_pcb"),
            about: format!("Panel of {} boards", made.copies),
            contents: made.text.into_bytes(),
        }];
        match std::fs::read_to_string(&self.project) {
            Ok(own) => files.push(File {
                name: format!("{name}.kicad_pro"),
                about: "Project of the panel".to_owned(),
                contents: ecad_panel::project(&own, made.copies)?.into_bytes(),
            }),
            Err(_) => notes.push("The board has no project file, so the panel has KiCad's usual rules.".to_owned()),
        }
        let note = |what: String| Finding {
            kind: FindingKind::Note,
            what,
            layer: None,
            at: None,
        };
        Ok((files, notes.into_iter().map(note).collect()))
    }
}

impl Workspace {
    /// The panel of the board as it is now, if it is asked for, or why it cannot be made.
    pub(super) fn panel_files(&self) -> Option<Result<PanelFiles, String>> {
        let choices = &self.settings.export;
        if !choices.panel {
            return None;
        }
        let Some(file) = self.design.file.clone() else {
            return Some(Err(
                "A panel is made from the board's file, and this board has none. Save it first.".into(),
            ));
        };
        Some(Ok(PanelFiles {
            project: file.path.with_extension("kicad_pro"),
            file,
            board: self.design.board.clone(),
            layout: choices.panel_layout.layout(),
            name: ecad_fab::safe_name(&self.design.name),
        }))
    }
}
