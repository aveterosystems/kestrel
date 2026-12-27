//! Working out the nets after an edit of the schematic, and all that goes by them, in the background.
//!
//! The sheets themselves show an edit at once. The lists, the lit nets, the findings and what the board would need
//! follow as soon as they are known.

use std::panic::{AssertUnwindSafe, catch_unwind};

use gpui::{AppContext, Context};

use crate::{design::sheet_files::SheetsAgain, workspace::Workspace};

impl Workspace {
    pub(crate) fn catch_up_draft(&mut self, cx: &mut Context<Self>) {
        // The board's own changes come first, as what it needs from the schematic is worked out for it as it is. A
        // board with other layers on its way is made from the design as it was, and would take this back.
        let is_changing = self.editing.is_behind() || self.editing.is_relayering();
        if self.drafting.catching_up.is_some() || !self.drafting.is_behind() || is_changing {
            return;
        }
        let state = (self.drafting.revision, self.editing.revision);
        let design = self.design.clone();
        let by = self.board_update.matching();
        let work = move || SheetsAgain::of(&design, design.schematic.clone(), by);
        // A fault in this must not take down a schematic with changes that are not saved.
        let made = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)) });
        self.drafting.catching_up = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                this.drafting.catching_up = None;
                match made {
                    Ok(again)
                        if (this.drafting.revision, this.editing.revision) == state
                            && !this.editing.is_relayering() =>
                    {
                        this.take_draft(again, cx);
                    }
                    // The next one is of the schematic as it is by then.
                    Ok(_) => this.catch_up_draft(cx),
                    Err(_) => this.flash("Couldn't refresh the schematic. Save it and reopen it.", cx),
                }
            });
        }));
    }

    fn take_draft(&mut self, again: SheetsAgain, cx: &mut Context<Self>) {
        self.drafting.known = self.drafting.revision;
        self.offer_update(&again.differences, cx);
        self.schematic_changed(again, cx);
        self.check_draft(cx);
    }
}
