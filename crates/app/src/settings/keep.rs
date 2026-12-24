//! Saving the settings soon after a change.

use gpui::Context;

use crate::{widgets::ms, workspace::Workspace};

impl Workspace {
    /// Saves soon, so a drag does not write the file at every step.
    pub fn keep(&mut self, cx: &mut Context<Self>) {
        self.saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ms(500)).await;
            let _ = this.update(cx, |this, _| this.save());
        }));
    }

    pub(crate) fn save(&mut self) {
        let Some(path) = &self.store else { return };
        if let Err(e) = self.set.save(path) {
            eprintln!("Could not save the settings: {e}");
        }
    }
}
