//! Going from sheet to sheet, and bringing things into view.

use std::sync::Arc;

use ecad_model::{Point, Rect};
use ecad_nets::{Item, Page};
use ecad_render::SheetScene;
use gpui::Context;

use crate::{
    drawings::{
        DrawingId, Thing,
        schematic::{CLOSE, SheetDraw, whole},
    },
    workspace::{View, Workspace},
};

impl Workspace {
    /// Changes how the schematic is drawn or looked at, and draws it again.
    pub(crate) fn update_sheet(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut SheetDraw)) {
        self.sheet_canvas.update(cx, |b, cx| change(b.change(cx)));
    }

    pub(super) fn sheet_scene(&self) -> Option<&Arc<SheetScene>> {
        self.design.sheets.get(self.sheet)?.as_ref()
    }

    pub(super) fn sheet_page(&self) -> Option<Page<'_>> {
        Page::new(&self.design.schematic, self.sheet)
    }

    /// Goes over to another sheet, with all of it in view.
    pub(crate) fn set_sheet(&mut self, i: usize, cx: &mut Context<Self>) {
        self.sheet = i;
        let scene = self.sheet_scene().cloned();
        let now = self.sheet_canvas.read(cx).drawer().scene.as_ref();
        if now.map(Arc::as_ptr) == scene.as_ref().map(Arc::as_ptr) {
            return;
        }
        if matches!(self.pointer.over, Some(Thing::Sheet(_))) {
            self.pointer.over = None;
        }
        self.pointer.last_click = self.pointer.last_click.filter(|m| m.0 != DrawingId::Sheet);
        self.update_sheet(cx, |b| {
            b.eye.arrive(whole(scene.as_deref()));
            b.scene = scene;
        });
        self.light_sheet(None, cx);
        cx.notify();
    }

    /// The same, making sure that the schematic can be seen.
    pub(crate) fn show_sheet(&mut self, i: usize, cx: &mut Context<Self>) {
        self.set_sheet(i, cx);
        let seen = self.view == View::Schematic || (self.view == View::Split && !self.settings.layout.twin);
        if !seen {
            self.settings.layout.twin = false;
            self.set_view(View::Split, cx);
        }
        cx.notify();
    }

    pub(crate) fn parent_sheet(&self) -> Option<usize> {
        self.design.schematic.instances.get(self.sheet)?.parent
    }

    /// Lights the net that is selected, from the place that was clicked if there was one, and otherwise brings what
    /// is selected into view.
    pub(crate) fn show_on_sheet(&mut self, from: Option<Point>, cx: &mut Context<Self>) {
        self.light_sheet(from, cx);
        let Some(scene) = self.sheet_scene().filter(|_| from.is_none()) else {
            return;
        };
        let mut area = Rect::EMPTY;
        let mut add = |i: Item| area = area.union(scene.item_bounds(i));
        self.picked_symbols().into_iter().for_each(&mut add);
        for n in self.lit_items_on_sheet() {
            let here = self.design.nets.items(n).iter().filter(|i| i.0 as usize == self.sheet);
            here.for_each(|i| add(i.1));
        }
        self.update_sheet(cx, |b| b.eye.reveal(area, CLOSE));
    }
}
