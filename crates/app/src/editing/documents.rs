//! What is saved in files of its own: the schematic and the board. Each knows by itself whether it has changed.

use crate::workspace::Workspace;

/// Something with changes that are saved, asked about and kept a copy of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Document {
    Schematic,
    Board,
}

impl Workspace {
    /// What has changes that would be lost. Nobody expects to keep those to the example.
    pub(crate) fn unsaved(&self) -> Vec<Document> {
        let schematic = self.design.schematic_file.is_some() && self.own_sheets().version() != self.drafting.saved;
        let board = self.design.file.is_some() && self.own_history().version() != self.editing.saved;
        let all = [(schematic, Document::Schematic), (board, Document::Board)];
        all.into_iter().filter(|(is, _)| *is).map(|(_, which)| which).collect()
    }

    pub(crate) fn has_changes(&self) -> bool {
        !self.unsaved().is_empty()
    }

    /// Goes up with every change of either.
    pub(crate) fn revisions(&self) -> (u64, u64) {
        (self.drafting.revision, self.editing.revision)
    }

    /// The name of its file.
    pub(super) fn file_name(&self, which: Document) -> String {
        let name = match which {
            Document::Schematic => self.design.schematic_file.as_ref().map(|file| file.name()),
            Document::Board => self.design.file.as_ref().map(|file| file.name()),
        };
        name.unwrap_or_default()
    }

    /// Why it can never be saved, if it cannot.
    pub(super) fn refuses(&self, which: Document) -> Option<&'static str> {
        match which {
            Document::Schematic => self.design.schematic_file.as_ref()?.refuses(),
            Document::Board => self.design.file.as_ref()?.refuses(),
        }
    }

    /// How many places of its files were damaged and put right.
    pub(super) fn repairs(&self, which: Document) -> usize {
        match which {
            Document::Schematic => self.design.schematic_file.as_ref().map_or(0, |file| file.repairs),
            Document::Board => self.design.file.as_ref().map_or(0, |file| file.repairs),
        }
    }

    /// What of the changes can be saved.
    pub(super) fn savable(&self) -> Vec<Document> {
        let mut all = self.unsaved();
        all.retain(|which| self.refuses(*which).is_none());
        all
    }

    /// The names of their files, as "a.kicad_sch and a.kicad_pcb".
    pub(super) fn file_names(&self, all: &[Document]) -> String {
        let names: Vec<String> = all.iter().map(|which| self.file_name(*which)).collect();
        names.join(" and ")
    }
}
