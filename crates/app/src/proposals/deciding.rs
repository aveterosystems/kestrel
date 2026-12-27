//! What the user makes of a proposal.

use gpui::Context;

use crate::workspace::Workspace;

impl Workspace {
    /// Takes the changes over, as one step to undo.
    pub(crate) fn accept_proposal(&mut self, cx: &mut Context<Self>) {
        self.show_proposal(true, cx);
        if !self.is_trying() {
            return;
        }
        if let Err(why) = self.keep_made_parts(cx) {
            return self.flash(format!("Nothing was accepted. {why}"), cx);
        }
        // The step that shows them is on the board already, and now stays.
        let count = self.proposals.open.as_ref().map_or(0, |open| open.said.len());
        self.proposals.close();
        self.use_made(Default::default());
        self.keep_recovery(cx);
        let changes = if count == 1 { "change" } else { "changes" };
        self.draft_decided(true, format!("{count} {changes} accepted"), cx);
    }

    /// Leaves the board as it is, and forgets the changes.
    pub(crate) fn reject_proposal(&mut self, cx: &mut Context<Self>) {
        self.withdraw_proposal(cx);
        self.draft_decided(false, "Changes rejected".to_owned(), cx);
    }
}
