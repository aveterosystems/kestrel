//! The 3D drawing of the footprint with its model, which takes the place of the flat one while it is on show.

use ecad_make::body::Part;
use gpui::{AnyElement, Context, IntoElement, MouseButton, Styled, div, prelude::*};

use crate::{
    parts::{Drawing, Stage, StageOf},
    workspace::Workspace,
};

impl Workspace {
    /// Goes over to the model, or back to the flat footprint.
    pub(crate) fn show_body(&mut self, is_shown: bool, cx: &mut Context<Self>) {
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        if editor.body.is_shown == is_shown {
            return;
        }
        editor.body.is_shown = is_shown;
        if is_shown {
            editor.body.stage.get_or_insert_with(|| Stage::new(cx));
            // What is selected on the flat footprint can't be seen here, so nothing must happen to it.
            editor.selection.clear();
            self.put_tool_away(cx);
            self.draw_body(cx);
        }
        cx.notify();
    }

    /// Whether the footprint editor is in front with the model on show.
    pub(crate) fn is_body_shown(&self) -> bool {
        let editor = self.footprint.open.as_deref().filter(|_| self.in_footprint());
        editor.is_some_and(|editor| editor.body.is_shown)
    }

    /// The solid, cut-out or pins that a command is for while the model is on show.
    pub(in crate::footprint_editor) fn body_part_on_show(&self) -> Option<Part> {
        let editor = self.footprint.open.as_deref().filter(|_| self.is_body_shown())?;
        editor.body_part()
    }

    /// Gives the drawing the model that was made last.
    pub(super) fn draw_body(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.footprint.open.as_deref().filter(|e| e.body.is_shown) else {
            return;
        };
        if let (Some(stage), Some(made)) = (&editor.body.stage, &editor.body.made) {
            stage.show_model(made.scene.clone(), made.library.clone(), cx);
        }
    }

    pub(in crate::footprint_editor) fn fit_body(&self, cx: &mut Context<Self>) {
        let stage = self.footprint.open.as_deref().and_then(|e| e.body.stage.as_ref());
        if let Some(stage) = stage {
            stage.model.update(cx, |canvas, cx| canvas.change(cx).eye.fit());
        }
    }

    pub(in crate::footprint_editor) fn body_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.footprint.open.as_deref();
        let shown = editor.and_then(|e| Some((e.body.stage.as_ref()?, e.body.made.as_ref()?)));
        let Some((stage, made)) = shown else {
            return div().into_any_element();
        };
        self.dress_stage(StageOf::Footprint, &made.scene.board, cx);
        let corners = self.pane_corners(1);
        stage.model.update(cx, |canvas, _| canvas.set_corners(corners));
        self.with_pointer((StageOf::Footprint, Drawing::Model), stage.model.clone(), cx)
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.panes_focus[1].focus(window, cx)),
            )
            .into_any_element()
    }
}
