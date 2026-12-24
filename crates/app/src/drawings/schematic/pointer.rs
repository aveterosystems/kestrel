//! What a click, a box or the pointer means on a sheet.

use ecad_model::{NetId, Point, Rect};
use ecad_nets::Item;
use gpui::{App, Context, MouseDownEvent};

use crate::{
    drawings::DrawingId,
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// The likeliest thing at a place that can be selected.
    pub(crate) fn sheet_thing(&self, at: Point, cx: &App) -> Option<Item> {
        let b = self.sheet_canvas.read(cx).drawer();
        let list = b.scene.as_ref()?.pick(&b.view(), at, b.eye.near());
        // A part's own texts stand for the part.
        let owner = |i| if let Item::Field(s, _) = i { Item::Symbol(s) } else { i };
        list.into_iter()
            .map(owner)
            .find(|i| !matches!(i, Item::Text(_) | Item::Shape(_)))
    }

    /// The part behind a symbol of this sheet.
    fn sheet_part_at(&self, symbol: u32) -> Option<usize> {
        let page = self.sheet_page()?;
        let y = page.sheet().symbols.get(symbol as usize)?;
        self.design.facts.part_of.get(page.reference(y)).copied()
    }

    fn sheet_net_at(&self, item: Item) -> Option<NetId> {
        let n = self.sheet_scene()?.net(item)?;
        let net = self.design.facts.net_of.get(n.0 as usize).copied();
        net.filter(|n| *n != NetId::NONE)
    }

    /// What a click on something selects. As on the board, a pin stands for its part first, and for its net once the
    /// part is selected.
    fn sheet_item_meant(&self, item: Item, net: bool) -> Selection {
        let on = self.sheet_net_at(item).map(Selection::Net);
        let alone = || Selection::Drawn(vec![(self.sheet as u32, item)]);
        match item {
            Item::Symbol(i) | Item::Pin(i, _) => {
                let part = self.sheet_part_at(i);
                let picked = part.is_some_and(|p| self.selected_parts().contains(&p));
                match (part, on) {
                    (_, Some(on)) if matches!(item, Item::Pin(..)) && (net || picked) => on,
                    (Some(p), _) => Selection::Parts(vec![p]),
                    // A power symbol is its net.
                    (None, on) => on.unwrap_or_else(alone),
                }
            }
            _ => on.unwrap_or_else(alone),
        }
    }

    pub(crate) fn sheet_meant(&self, at: Point, net: bool, cx: &App) -> Selection {
        self.sheet_thing(at, cx)
            .map_or(Selection::Nothing, |i| self.sheet_item_meant(i, net))
    }

    pub(crate) fn sheet_click(&mut self, at: Point, add: bool, net: bool, cx: &mut Context<Self>) {
        let pick = match self.sheet_thing(at, cx) {
            // Adding is always about parts, never a whole net.
            Some(Item::Pin(i, _)) if add => self.sheet_item_meant(Item::Symbol(i), false),
            Some(i) => self.sheet_item_meant(i, net),
            None => Selection::Nothing,
        };
        if add && matches!(pick, Selection::Nothing | Selection::Net(_)) {
            return;
        }
        let pick = if add { self.selection.joined(pick) } else { pick };
        self.pointer.clicked = Some((DrawingId::Sheet, at));
        self.select(pick, false, cx);
    }

    /// What is in a box: parts if there are any, and otherwise the child sheets.
    pub(crate) fn sheet_box(&self, area: Rect, touching: bool, _: &App) -> Selection {
        let list = self.sheet_scene().map_or(vec![], |s| s.pick_box(area, touching));
        let mut parts: Vec<usize> = list
            .iter()
            .filter_map(|i| {
                if let Item::Symbol(i) = i {
                    self.sheet_part_at(*i)
                } else {
                    None
                }
            })
            .collect();
        parts.sort_unstable();
        parts.dedup();
        if !parts.is_empty() {
            return Selection::Parts(parts);
        }
        let here = self.sheet as u32;
        let sheets: Vec<_> = list
            .into_iter()
            .filter(|i| matches!(i, Item::Sheet(_)))
            .map(|i| (here, i))
            .collect();
        if sheets.is_empty() {
            Selection::Nothing
        } else {
            Selection::Drawn(sheets)
        }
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
