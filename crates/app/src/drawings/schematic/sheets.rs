//! Going from sheet to sheet, and bringing things into view.

use std::sync::Arc;

use ecad_model::{Point, Rect};
use ecad_nets::Item;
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

    /// Shows a sheet as it is now, looked at as before.
    pub(crate) fn show_scene(&mut self, scene: Option<Arc<SheetScene>>, cx: &mut Context<Self>) {
        let now = self.sheet_canvas.read(cx).drawer().scene.as_ref();
        if now.map(Arc::as_ptr) == scene.as_ref().map(Arc::as_ptr) {
            return;
        }
        self.update_sheet(cx, |b| {
            // The nets are worked out again after an edit, and are lit again then.
            b.light = b
                .light
                .take()
                .filter(|_| scene.as_ref().is_some_and(|s| Arc::ptr_eq(s.whole(), s)));
            b.eye.reaches(whole(scene.as_deref()));
            b.scene = scene;
        });
    }

    pub(crate) fn sheet_scene(&self) -> Option<&Arc<SheetScene>> {
        self.design.sheets.get(self.sheet)?.as_ref()
    }

    /// Goes over to another sheet, with all of it in view.
    pub(crate) fn set_sheet(&mut self, i: usize, cx: &mut Context<Self>) {
        if i != self.sheet {
            self.put_back_on_sheet(cx);
        }
        let is_other = i != self.sheet;
        self.sheet = i;
        if is_other {
            self.search_texts(cx);
        }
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
            b.film.skip();
        });
        self.sheet_watched(cx);
        self.light_sheet(None, cx);
        cx.notify();
    }

    /// The same, making sure that the schematic can be seen. Two drawings side by side stay so.
    pub(crate) fn show_sheet(&mut self, i: usize, cx: &mut Context<Self>) {
        self.set_sheet(i, cx);
        if self.view == View::Split {
            self.settings.layout.twin = false;
        } else {
            self.set_view(View::Schematic, cx);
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
