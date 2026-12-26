//! Choosing the drawing and reading it, away from the window.

use std::{path::PathBuf, sync::Arc};

use ecad_dxf::Dxf;
use gpui::{AppContext, Context, PathPromptOptions, Window};

use crate::{overlays::Popover, workspace::Workspace};

impl Workspace {
    /// Asks for the drawing to import.
    pub(crate) fn ask_for_dxf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.design.has_board {
            return self.flash("Open a board first, then import a drawing onto it.", cx);
        }
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update_in(cx, |this, window, cx| this.read_dxf(path, window, cx));
        })
        .detach();
    }

    /// Reads the drawing the file dialogue gave, then asks how to place it.
    pub(crate) fn read_dxf(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let read = cx.background_spawn({
            let path = path.clone();
            async move { Dxf::read(&path) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| match read {
                Ok(drawing) => {
                    this.dxf.drawing = Some(Arc::new(drawing));
                    this.dxf.name = path
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into());
                    this.open_popover(Popover::Dxf, None, window, cx);
                }
                Err(why) => this.flash(why.to_string(), cx),
            });
        })
        .detach();
    }
}
