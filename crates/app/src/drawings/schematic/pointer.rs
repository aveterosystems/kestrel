//! What a click, a box or the pointer means on a sheet.

use ecad_edit::schematic::drawing_of;
use ecad_model::{NetId, Point, Rect};
use ecad_nets::{Item, Page, whole_wire};
use gpui::{App, Context, MouseDownEvent};

use crate::{
    drafting::whole,
    drawings::DrawingId,
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// The likeliest thing at a place.
    pub(crate) fn sheet_thing(&self, at: Point, cx: &App) -> Option<Item> {
        self.sheet_things(at, cx).into_iter().next()
    }

    /// Everything at a place, the likeliest first.
    pub(crate) fn sheet_things(&self, at: Point, cx: &App) -> Vec<Item> {
        let b = self.sheet_canvas.read(cx).drawer();
        let scene = b.scene.as_ref().filter(|_| b.film.is_empty());
        scene.map_or(vec![], |scene| scene.pick(&b.view(), at, b.eye.near()))
    }

    fn sheet_net_at(&self, item: Item) -> Option<NetId> {
        let n = self.sheet_scene()?.net(item)?;
        let net = self.design.facts.net_of.get(n.0 as usize).copied();
        net.filter(|n| *n != NetId::NONE)
    }

    /// What something is part of: a pin of its symbol, a piece of wire of the whole wire, and a line of all that are
    /// one drawing with it.
    pub(crate) fn whole_on_sheet(&self, item: Item) -> Selection {
        let page = Page::new(&self.design.schematic, self.sheet);
        let pieces = match (item, page) {
            (Item::Wire(n), Some(page)) => whole_wire(page, n).into_iter().map(Item::Wire).collect(),
            (Item::Shape(n), Some(page)) => match drawing_of(page.sheet(), n) {
                lines if lines.is_empty() => vec![self.on_sheet_shown(item)],
                lines => lines.into_iter().map(Item::Shape).collect(),
            },
            _ => vec![whole(item)],
        };
        Selection::on_sheets(pieces.into_iter().map(|i| (self.sheet as u32, i)).collect())
    }

    /// What a click on something selects. As on the board, a pin stands for its part first, and for its net once the
    /// part is selected. A wire is taken whole first, and then the piece that is clicked.
    pub(crate) fn sheet_item_meant(&self, item: Item, net: bool) -> Selection {
        let mut thing = self.whole_on_sheet(item);
        if !net && matches!(item, Item::Wire(_)) && thing.holds(&self.selection) {
            thing = Selection::Drawn(vec![(self.sheet as u32, item)]);
        }
        let on = || self.sheet_net_at(item).map(Selection::Net);
        let is_net = net || matches!(item, Item::Pin(..)) && self.selection == thing;
        Some(is_net).filter(|is| *is).and_then(|_| on()).unwrap_or(thing)
    }

    pub(crate) fn sheet_meant(&self, at: Point, net: bool, cx: &App) -> Selection {
        self.sheet_thing(at, cx).map_or(Selection::Nothing, |i| {
            self.sheet_item_meant(self.cell_meant(i, at, true), net)
        })
    }

    pub(crate) fn sheet_click(&mut self, at: Point, add: bool, net: bool, cx: &mut Context<Self>) {
        let pick = match self.sheet_thing(at, cx) {
            // Adding is always about things, never a whole net.
            Some(i) if add => self.whole_on_sheet(self.cell_meant(i, at, true)),
            Some(i) => self.sheet_item_meant(self.cell_meant(i, at, false), net),
            None => Selection::Nothing,
        };
        if add && pick == Selection::Nothing {
            return;
        }
        let pick = if add { self.selection.joined(pick) } else { pick };
        self.pointer.clicked = Some((DrawingId::Sheet, at));
        self.select(pick, false, cx);
        self.light_bus(at, net && !add, cx);
    }

    /// Selects what lies beneath what is selected at the pointer, and in the end the top one again. False when there
    /// are no two things there.
    pub(crate) fn select_beneath(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(at) = self.pointer_on_sheet().filter(|_| self.sheet_active()) else {
            return false;
        };
        let mut things: Vec<Selection> = vec![];
        for item in self.sheet_things(at, cx) {
            let thing = self.whole_on_sheet(item);
            if !things.contains(&thing) {
                things.push(thing);
            }
        }
        if things.len() < 2 {
            return false;
        }
        let now = things.iter().position(|thing| thing.holds(&self.selection));
        let next = things.swap_remove(now.map_or(0, |n| (n + 1) % things.len()));
        self.pointer.clicked = Some((DrawingId::Sheet, at));
        self.select(next, false, cx);
        true
    }

    /// Everything in a box. What is part of something else goes with that, unless cells beside it are selected.
    pub(crate) fn sheet_box(&self, area: Rect, touching: bool, cx: &App) -> Selection {
        if let Some(cells) = self.cells_in_box(area) {
            return cells;
        }
        let is_itself = self.sheet_canvas.read(cx).drawer().film.is_empty();
        let list = self
            .sheet_scene()
            .filter(|_| is_itself)
            .map_or(vec![], |s| s.pick_box(area, touching));
        let is_whole = |i: &Item| !matches!(i, Item::Pin(..) | Item::Field(..) | Item::SheetPin(..));
        let here = self.sheet as u32;
        let list = list.into_iter().filter(is_whole);
        Selection::on_sheets(list.map(|i| (here, self.on_sheet_shown(i))).collect())
    }

    /// Something on the sheet on show, where a text stands for the box round it.
    fn on_sheet_shown(&self, item: Item) -> Item {
        let on = self.design.schematic.instances.get(self.sheet);
        on.map_or(item, |on| self.or_boxed_text(on.sheet as u32, item))
    }

    /// Opens the child sheet under the pointer. True when there was one.
    pub(crate) fn enter_child_sheet(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(at) = self.drawing_position(DrawingId::Sheet, e.position, cx) else {
            return false;
        };
        let child = match self.sheet_thing(at, cx) {
            Some(Item::Sheet(i) | Item::SheetPin(i, _)) => self.design.child(self.sheet, i),
            _ => None,
        };
        let Some(child) = child else { return false };
        if matches!(self.selection, Selection::Drawn(_)) {
            self.select(Selection::Nothing, true, cx);
        }
        self.set_sheet(child, cx);
        true
    }
}
