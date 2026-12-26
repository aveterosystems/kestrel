//! Putting an editor's view in front, asking for the file of a library part, and waiting for the libraries to be read
//! to open a part of theirs.

use std::path::PathBuf;

use gpui::{Context, PathPromptOptions, Task, Window};

use crate::{
    widgets::ms,
    workspace::{View, Workspace},
};

/// Finds a part of the libraries by its name: `None` while they are read.
pub(crate) type Find<T> = fn(&mut Workspace, &str, &mut Context<Workspace>) -> Option<Result<T, String>>;

/// Opens what was found or chosen.
pub(crate) type Open<T> = fn(&mut Workspace, T, &mut Window, &mut Context<Workspace>);

impl Workspace {
    /// Puts an editor's view in front with the select tool, and the keys going to its drawing.
    pub(crate) fn show_editor(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        self.set_view(view, cx);
        // At once: while the pane slid in, the drawing grew under the pointer and the first clicks missed.
        self.sliding.next = None;
        self.tool = "select";
        self.panes_focus[1].focus(window, cx);
        cx.notify();
    }

    /// Asks for one file, and opens it.
    pub(crate) fn ask_for_library_file(
        &mut self,
        prompt: &'static str,
        open: Open<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update_in(cx, |this, window, cx| open(this, path, window, cx));
        })
        .detach();
    }

    /// Opens a part of the libraries by its name, such as `Device:R`, once the libraries are read. Gives the work
    /// that waits for them, if it has to.
    pub(crate) fn open_from_libraries<T: 'static>(
        &mut self,
        name: String,
        find: Find<T>,
        open: Open<T>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        match find(self, &name, cx) {
            Some(Ok(found)) => {
                open(self, found, window, cx);
                return None;
            }
            Some(Err(why)) => {
                self.flash(why, cx);
                return None;
            }
            None => {}
        }
        self.flash("Reading the libraries first…", cx);
        Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(ms(250)).await;
                let opened = this.update_in(cx, |this, window, cx| {
                    match find(this, &name, cx)? {
                        Ok(found) => open(this, found, window, cx),
                        Err(why) => this.flash(why, cx),
                    }
                    Some(())
                });
                // The window is gone, or the part was found or not.
                if !matches!(opened, Ok(None)) {
                    break;
                }
            }
        }))
    }
}
