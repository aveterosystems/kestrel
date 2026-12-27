//! The symbol filling its pane, the grid it is drawn on, and what the shared pointer needs to know of it. What clicks,
//! drags and the wheel do is in `library_editor::pointer`.

use ecad_edit::symbol::{Command, Item};
use ecad_model::{Nm, Point, Rect};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, div};

use super::SymbolEditor;
use crate::{
    drawings::{eye::Eye, schematic::GRID},
    library_editor::{PartEditor, Pointing},
    workspace::Workspace,
};

/// The grids a symbol may be drawn on: 10, 25, 50 and 100 mil, as KiCad offers.
pub(crate) const SYMBOL_GRIDS: [Nm; 4] = [254_000, 635_000, GRID, 2_540_000];

impl Workspace {
    /// The grid of the symbol, when the symbol editor is in front.
    pub(crate) fn symbol_grid(&self) -> Option<Nm> {
        self.symbol
            .open
            .as_deref()
            .filter(|_| self.in_symbol())
            .map(|editor| editor.grid)
    }

    /// Draws symbols on another grid, this one and those after it.
    pub(crate) fn set_symbol_grid(&mut self, grid: Nm, cx: &mut Context<Self>) {
        self.settings.symbol_grid = grid;
        self.save_settings_soon(cx);
        if let Some(editor) = self.symbol.open.as_deref_mut() {
            editor.grid = grid;
        }
        cx.notify();
    }

    /// The canvas of the symbol with everything the pointer does on it.
    pub(crate) fn symbol_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.symbol.open.as_deref() else {
            return div().into_any_element();
        };
        let look = self.symbol_look(editor, cx);
        let corners = self.pane_corners(1);
        editor.canvas.update(cx, |canvas, cx| {
            canvas.set_corners(corners);
            if !canvas.drawer().shows_look(&look) {
                canvas.change(cx).look_edited(&look);
            }
        });
        self.part_view::<SymbolEditor>("symbol", cx)
            .child(editor.canvas.clone())
            .into_any_element()
    }
}

impl PartEditor for SymbolEditor {
    type Item = Item;

    fn open(workspace: &Workspace) -> Option<&Self> {
        workspace.symbol.open.as_deref()
    }

    fn open_mut(workspace: &mut Workspace) -> Option<&mut Self> {
        workspace.symbol.open.as_deref_mut()
    }

    fn pointing(&mut self) -> &mut Pointing<Item> {
        &mut self.pointing
    }

    fn selection(&mut self) -> &mut Vec<Item> {
        &mut self.selection
    }

    fn things_at(&self, at: Point, cx: &App) -> Vec<Item> {
        let shown = self.shown();
        let drawer = self.canvas.read(cx).drawer();
        drawer
            .things_at(at)
            .into_iter()
            .filter_map(|d| shown.item_of(d))
            .collect()
    }

    fn things_in(&self, area: Rect, touching: bool, cx: &App) -> Vec<Item> {
        let shown = self.shown();
        let drawer = self.canvas.read(cx).drawer();
        let found = drawer.things_in(area, touching).into_iter();
        found.filter_map(|d| shown.item_of(d)).collect()
    }

    fn place(&self, at: [f64; 2], cx: &App) -> Point {
        self.canvas.read(cx).drawer().eye.place(at)
    }

    fn move_eye(&self, cx: &mut App, change: impl FnOnce(&mut Eye)) {
        self.canvas.update(cx, |canvas, cx| change(&mut canvas.change(cx).eye));
    }

    fn grid(workspace: &Workspace) -> i64 {
        workspace.symbol.open.as_deref().map_or(GRID, |editor| editor.grid)
    }

    fn moved(workspace: &mut Workspace, items: Vec<Item>, by: Point, cx: &mut Context<Workspace>) {
        workspace.edit_symbol_with(&Command::Move { items, by }, cx);
    }

    fn changed(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
        workspace.symbol_changed(cx);
    }

    fn tool_clicked(workspace: &mut Workspace, at: Point, twice: bool, cx: &mut Context<Workspace>) {
        workspace.symbol_tool_clicked(at, twice, cx);
    }

    fn take_back_point(workspace: &mut Workspace, cx: &mut Context<Workspace>) -> bool {
        workspace.take_back_symbol_point(cx)
    }
}
