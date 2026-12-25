//! Seeing to it that no file gets old copper without the user knowing.

use gpui::{Context, PromptButton, PromptLevel, Window};

use super::leaving::Question;
use crate::{refilling::Wanted, workspace::Workspace};

/// Writes the board in one way or another.
pub(super) trait Save: FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static {}

impl<F: FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static> Save for F {}

impl Workspace {
    /// Whether areas are out of date and the user has not said that this is fine.
    pub(super) fn has_old_areas_to_save(&self) -> bool {
        self.areas_are_old() && self.editing.old_areas_known != Some(self.editing.history.version())
    }

    /// Calls `save` as soon as the areas are filled, or asks what to do if they will not be.
    pub(super) fn fill_and_save(&mut self, save: impl Save, window: &mut Window, cx: &mut Context<Self>) {
        match self.until_refilled() {
            Some(filled) => self.save_after(filled, save, window, cx),
            None => self.ask_about_areas(save, window, cx),
        }
    }

    fn save_after(
        &mut self,
        filled: async_channel::Receiver<()>,
        save: impl Save,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.flash("Saving once the copper areas are filled.", cx);
        let edition = self.edition;
        cx.spawn_in(window, async move |this, cx| {
            // Nothing is ever sent. It fails when they are done.
            let _ = filled.recv().await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.edition == edition {
                    save(this, window, cx);
                }
            });
        })
        .detach();
    }

    fn ask_about_areas(&mut self, save: impl Save, window: &mut Window, cx: &mut Context<Self>) {
        let [as_it_is, cancel] = [PromptButton::new("Save as it is"), PromptButton::cancel("Cancel")];
        let failed = self.refilling.failed.clone();
        let can = failed.is_none();
        let question = match failed {
            None => Question {
                level: PromptLevel::Warning,
                words: "The copper areas are out of date. Refill them before saving?".into(),
                detail: "The board has changed since they were filled. Their copper may touch what it should not."
                    .into(),
                answers: &[PromptButton::ok("Refill and save"), as_it_is, cancel],
            },
            Some(why) => Question {
                level: PromptLevel::Warning,
                words: "The copper areas are out of date and could not be filled. Save anyway?".into(),
                detail: format!("{why} Refill them in KiCad before the board is made."),
                answers: &[as_it_is, cancel],
            },
        };
        self.ask(question, window, cx, move |this, answer, window, cx| {
            match answer + usize::from(!can) {
                0 => {
                    this.refill(Wanted::Old, cx);
                    save(this, window, cx);
                }
                1 => {
                    this.editing.old_areas_known = Some(this.editing.history.version());
                    save(this, window, cx);
                }
                _ => {}
            }
        });
    }
}
