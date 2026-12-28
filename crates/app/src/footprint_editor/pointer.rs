//! The footprint filling its pane, and what the shared pointer needs to know of it. What clicks, drags and the wheel
//! do is in `library_editor::pointer`.

use ecad_edit::footprint::{Command, Item};
use ecad_model::{Point, Rect};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Styled, div};

use super::{FootprintEditor, picture::item_of};
use crate::{
    drawings::eye::Eye,
    library_editor::{PartEditor, Pointing},
    workspace::Workspace,
};

impl Workspace {
    /// The canvas of the footprint with everything the pointer does on it.
    pub(crate) fn footprint_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.footprint.open.as_deref() else {
            return div().into_any_element();
        };
        if editor.body.is_shown {
            return self.body_view(cx);
        }
        let look = self.footprint_look(editor, cx);
        let corners = self.pane_corners(1);
        editor.canvas.update(cx, |canvas, cx| {
            canvas.set_corners(corners);
            if !canvas.drawer().shows_look(&look) {
                canvas.change(cx).look_edited(&look);
            }
        });
        let failed = editor.on_card.borrow().failed().map(str::to_owned);
        self.part_view::<FootprintEditor>("footprint", cx)
            .child(editor.canvas.clone())
            .children(failed.map(|why| {
                let note = div().absolute().inset_0().flex().items_center().justify_center();
                note.text_color(self.theme.ink2).child(why)
            }))
            .into_any_element()
    }
}

impl PartEditor for FootprintEditor {
    type Item = Item;

    fn open(workspace: &Workspace) -> Option<&Self> {
        workspace.footprint.open.as_deref()
    }

    fn open_mut(workspace: &mut Workspace) -> Option<&mut Self> {
        workspace.footprint.open.as_deref_mut()
    }

    fn pointing(&mut self) -> &mut Pointing<Item> {
        &mut self.pointing
    }

    fn selection(&mut self) -> &mut Vec<Item> {
        &mut self.selection
    }

    fn things_at(&self, at: Point, cx: &App) -> Vec<Item> {
        let drawer = self.canvas.read(cx).drawer();
        drawer.things_at(at).into_iter().filter_map(item_of).collect()
    }

    fn things_in(&self, area: Rect, touching: bool, cx: &App) -> Vec<Item> {
        let drawer = self.canvas.read(cx).drawer();
        let found = drawer.things_in(area, touching).into_iter();
        found.filter_map(item_of).collect()
    }

    fn place(&self, at: [f64; 2], cx: &App) -> Point {
        self.canvas.read(cx).drawer().eye.place(at)
    }

    fn move_eye(&self, cx: &mut App, change: impl FnOnce(&mut Eye)) {
        self.canvas.update(cx, |canvas, cx| change(&mut canvas.change(cx).eye));
    }

    fn grid(workspace: &Workspace) -> i64 {
        workspace.grid_step()
    }

    fn moved(workspace: &mut Workspace, items: Vec<Item>, by: Point, cx: &mut Context<Workspace>) {
        workspace.edit_footprint_with(&Command::Move { items, by }, cx);
    }

    fn changed(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
        workspace.footprint_changed(cx);
    }

    fn tool_clicked(workspace: &mut Workspace, at: Point, twice: bool, cx: &mut Context<Workspace>) {
        workspace.footprint_tool_clicked(at, twice, cx);
    }

    fn take_back_point(workspace: &mut Workspace, cx: &mut Context<Workspace>) -> bool {
        workspace.take_back_point(cx)
    }
}
