//! Putting a frame with a title and notes around parts, as the blocks have that the assistant draws.

use ecad_arrange::{block_of, frame_block};
use ecad_edit::schematic::SheetItem;
use gpui::{Context, Window};

use crate::{checks::standing::capital, drafting::chosen::places, sheet_tools::Naming, workspace::Workspace};

impl Workspace {
    /// Asks for the title and the notes of a block around what is selected, with those it has.
    pub(crate) fn ask_for_block(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.chosen_on_sheets();
        let schematic = self.drafting.history.schematic();
        let at = places(schematic, &items, &self.displaced(&items)).min;
        let words = block_of(schematic, &items).map_or_else(String::new, |(title, notes)| format!("{title}\n{notes}"));
        self.ask_name(at, words.trim_end(), Naming::Block(items), window, cx);
    }

    /// Puts the frame there, or changes the one there is. The first line is the title, and the others are the notes.
    /// False when it has no room.
    pub(crate) fn frame_as_block(&mut self, items: &[SheetItem], words: &str, cx: &mut Context<Self>) -> bool {
        let (title, notes) = words.split_once('\n').unwrap_or((words, ""));
        let framed = frame_block(self.drafting.history.schematic(), items, title.trim(), notes.trim());
        match &framed {
            Ok(outcomes) if outcomes.is_empty() => {}
            Ok(outcomes) => self.draft_as_one(outcomes, "Frame as block", cx),
            Err(why) => self.flash(capital(&why.to_string()), cx),
        }
        framed.is_ok()
    }
}
