//! Opening a footprint's file, a new footprint or that of a placed part, and closing it again.

use std::{path::PathBuf, sync::Arc};

use ecad_edit::footprint::History;
use ecad_kicad::{new_footprint, parse_footprint};
use ecad_model::{Board, LayerId, PadKind};
use ecad_parts::plain_layers;
use ecad_render::Scene;
use gpui::{AppContext, Context, PathPromptOptions, Window};

use crate::{
    drawings::board,
    footprint_editor::{FootprintEditor, picture::extent},
    widgets::ms,
    workspace::{View, Workspace},
};

/// The name a new footprint has until it is saved under another.
const NEW_NAME: &str = "New_footprint";

impl Workspace {
    /// Opens a footprint of the libraries by its name, such as `Package_SO:SOIC-8_3.9x4.9mm_P1.27mm`, once the
    /// libraries are read.
    pub(crate) fn edit_footprint(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        match self.footprint_file(&name, cx) {
            Some(Ok(path)) => return self.open_footprint_file(path, window, cx),
            Some(Err(why)) => return self.flash(why, cx),
            None => {}
        }
        self.flash("Reading the libraries first…", cx);
        self.footprint.waiting = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(ms(250)).await;
                let opened = this.update_in(cx, |this, window, cx| {
                    let found = this.footprint_file(&name, cx)?;
                    match found {
                        Ok(path) => this.open_footprint_file(path, window, cx),
                        Err(why) => this.flash(why, cx),
                    }
                    Some(())
                });
                // The window is gone, or the footprint was found or not.
                if !matches!(opened, Ok(None)) {
                    break;
                }
            }
        }));
    }

    /// Asks for a footprint's file and opens it.
    pub(crate) fn ask_for_footprint_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Edit footprint".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update_in(cx, |this, window, cx| this.open_footprint_file(path, window, cx));
        })
        .detach();
    }

    /// Reads a footprint's file in the background and opens it.
    pub(crate) fn open_footprint_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let at = path.clone();
        let read = cx.background_spawn(async move {
            let text = std::fs::read(&at).map_err(|e| e.to_string())?;
            parse_footprint(text, &at, &plain_layers()).map_err(|e| e.to_string())
        });
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| match read {
                Ok(read) => this.start_footprint(Some(path), read.text, read.footprint, window, cx),
                Err(why) => this.flash(format!("The footprint could not be opened: {why}"), cx),
            });
        })
        .detach();
    }

    /// Opens an empty footprint with only its reference and value.
    pub(crate) fn new_footprint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = new_footprint(NEW_NAME);
        let read = parse_footprint(text.into_bytes(), NEW_NAME.as_ref(), &plain_layers());
        match read {
            Ok(read) => self.start_footprint(None, read.text, read.footprint, window, cx),
            Err(why) => self.flash(format!("A new footprint could not be made: {why}"), cx),
        }
    }

    /// Opens the footprint in the editor, once the one that is open there is safe.
    fn start_footprint(
        &mut self,
        file: Option<PathBuf>,
        text: Arc<str>,
        footprint: ecad_model::Footprint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.footprint.open.as_ref().is_some_and(|e| e.has_changes()) {
            let then = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.footprint.open = None;
                this.start_footprint(file, text, footprint, window, cx);
            };
            return self.save_footprint_first(then, window, cx);
        }
        let history = History::new(footprint, Arc::new(plain_layers()));
        let area = extent(history.footprint(), history.layers());
        let on_card = board::SharedBoardOnCard::default();
        let empty = Arc::new(Scene::build(&Board::default()));
        let canvas = board::canvas(empty, on_card.clone(), cx);
        canvas.update(cx, |canvas, cx| canvas.change(cx).show_area(area));
        let next_number = super::tools::next_free_number(history.footprint());
        self.footprint.open = Some(Box::new(FootprintEditor {
            saved: history.version(),
            file,
            text,
            history,
            selection: vec![],
            hovered: None,
            canvas,
            on_card,
            drawn: u64::MAX,
            drawing: None,
            findings: vec![],
            checked: None,
            checking: None,
            layer: silk_layer(),
            pad_kind: PadKind::Smd,
            points: vec![],
            pointer: None,
            measured: None,
            pressed_at: None,
            boxed: None,
            carried: None,
            boxes: Default::default(),
            rows: Default::default(),
            next_number,
        }));
        self.footprint_changed(cx);
        self.set_view(View::Footprint, cx);
        self.tool = "select";
        self.panes_focus[1].focus(window, cx);
        cx.notify();
    }

    /// Closes the footprint editor, once its changes are safe, and goes back to the board.
    pub(crate) fn close_footprint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let then = |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            this.footprint.open = None;
            if this.view == View::Footprint {
                this.set_view(View::Board, cx);
            }
            this.keep_browse_kind_sensible(cx);
            cx.notify();
        };
        self.save_footprint_first(then, window, cx);
    }
}

/// The top silkscreen in the layers footprints are read for, which drawing starts on.
fn silk_layer() -> LayerId {
    let layers = plain_layers();
    let at = layers.iter().position(|l| &*l.name == "F.SilkS").unwrap_or(0);
    LayerId(at as u8)
}
