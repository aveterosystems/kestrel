//! What follows once the schematic is in its files.

use std::sync::Arc;

use gpui::Context;

use crate::{
    design::{Design, board_file::Saving, schematic_file::SheetsSaved},
    workspace::Workspace,
};

impl Workspace {
    /// Remembers what has been saved, and what the files are known by now. So nobody takes the program's own save for
    /// that of another one.
    pub(crate) fn sheets_written(&mut self, saved: SheetsSaved, version: u64, cx: &mut Context<Self>) -> Saving {
        self.design = Arc::new(Design {
            sheet_files: Arc::new(self.design.sheet_files.with(saved.stamps)),
            ..(*self.design).clone()
        });
        self.drafting.written = saved.written;
        if matches!(saved.done, Saving::Done { .. }) {
            self.drafting.saved = version;
        }
        self.watch_schematic(cx);
        saved.done
    }
}
