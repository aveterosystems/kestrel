//! Saving the settings soon after a change.

use std::path::PathBuf;

use gpui::{Context, Task};

use crate::{widgets::ms, workspace::Workspace};

/// Where the settings are saved. Without a place they are not.
pub(crate) struct SettingsFile {
    pub path: Option<PathBuf>,
    /// Saves them after a short wait.
    saving: Option<Task<()>>,
}

impl SettingsFile {
    pub(crate) fn new() -> Self {
        Self {
            path: super::path(),
            saving: None,
        }
    }
}

impl Workspace {
    /// Saves soon, so a drag does not write the file at every step.
    pub(crate) fn save_settings_soon(&mut self, cx: &mut Context<Self>) {
        self.keep_arrangement();
        self.settings_file.saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ms(500)).await;
            let _ = this.update(cx, |this, _| this.save_settings());
        }));
    }

    pub(crate) fn save_settings(&mut self) {
        let Some(path) = &self.settings_file.path else { return };
        if let Err(e) = self.settings.save(path) {
            eprintln!("Could not save the settings: {e}");
        }
    }
}
