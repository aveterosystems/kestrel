//! Things that go with the pointer over a sheet: dragged from their place, moved by the keyboard, or new. The
//! schematic itself only changes when they land, which is one step.

use ecad_edit::schematic::{Command, Error, SheetItem};
use ecad_model::Point;
use ecad_nets::Item;
use gpui::{App, Context, Modifiers};

use crate::{
    design::drafted::patched,
    drafting::{carried::Carried, fresh::Template},
    drawings::{DrawingId, Thing, schematic::GRID},
    editing::places::snapped,
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// Takes up what is under a pointer that was pressed and moved: the selection if it is part of that, and
    /// otherwise the thing alone. Of a wire it takes the piece under the pointer, and what that joins stretches. False
    /// when a box is meant.
    pub(crate) fn pick_up_on_sheet(&mut self, at: Point, modifiers: Modifiers, cx: &mut Context<Self>) -> bool {
        if modifiers.shift || !self.can_draft() {
            return false;
        }
        if let Some(corner) = self.wire_corner_at(at, cx) {
            self.carry_drawn(Some(at), true, Some(corner), cx);
            return true;
        }
        let Some(item) = self.sheet_thing(at, cx).map(whole) else {
            return false;
        };
        let sheet = self.design.schematic.instances[self.sheet].sheet as u32;
        let selected = self.things_of(&self.selection).contains(&SheetItem { sheet, item });
        // A shape, a picture or a table can lie under everything else, so pressing on it means a box until it is selected.
        if !selected && matches!(item, Item::Shape(_) | Item::Picture(_) | Item::Table(_)) {
            return false;
        }
        if !selected || matches!(item, Item::Wire(_)) && self.selected_wire().is_some() {
            self.pointer.clicked = Some((DrawingId::Sheet, at));
            self.select(Selection::Drawn(vec![(self.sheet as u32, item)]), false, cx);
        }
        self.carry_on_sheet(Some(at), true, cx);
        true
    }

    /// Moves the selection with the pointer until it is placed, or for as long as the button is `held`.
    pub(super) fn carry_on_sheet(&mut self, grab: Option<Point>, held: bool, cx: &mut Context<Self>) {
        self.carry_drawn(grab, held, None, cx);
    }

    fn carry_drawn(
        &mut self,
        grab: Option<Point>,
        held: bool,
        corner: Option<(SheetItem, Point)>,
        cx: &mut Context<Self>,
    ) {
        let items = self.chosen_on_sheets();
        self.take_in_hand(
            Carried {
                displaced: self.displaced(&items),
                items,
                corner,
                outcomes: vec![],
                name: if corner.is_some() { "Move corner" } else { "Move" },
                grab,
                at: None,
                by: Point::ZERO,
                held,
                loose: false,
                is_new: false,
                template: None,
                now: None,
            },
            cx,
        );
    }

    /// Carries what a command puts on the sheet, until it is placed. `about` is the place of it that the pointer has,
    /// and `template` what it is made from if another one follows it.
    pub(super) fn carry_new_on_sheet(
        &mut self,
        command: &Command,
        about: Point,
        template: Option<Template>,
        cx: &mut Context<Self>,
    ) {
        let made = match command.on(self.drafting.history.schematic()) {
            Ok(made) => made,
            Err(why) => return self.flash(why.to_string(), cx),
        };
        let at = self.pointer_on_sheet().unwrap_or_else(|| self.middle_of_sheet(cx));
        self.take_in_hand(
            Carried {
                items: made.change.added.clone(),
                displaced: vec![],
                corner: None,
                outcomes: vec![made],
                name: command.name(),
                grab: Some(about),
                at: Some(at),
                by: self.place_for(template.as_ref(), at, cx) - about,
                held: false,
                loose: false,
                is_new: true,
                template,
                now: None,
            },
            cx,
        );
    }

    fn take_in_hand(&mut self, mut carried: Carried, cx: &mut Context<Self>) {
        self.pointer.over = None;
        let base = self.drafting.history.schematic();
        if let Err(why) = carried.put(base) {
            return self.flash(why.to_string(), cx);
        }
        let locked = carried.now.as_ref().map_or(vec![], |now| now.locked.clone());
        if !locked.is_empty() && locked.len() == carried.items.len() {
            return self.say_what_stayed(&locked, false, cx);
        }
        self.drafting.carried = Some(carried);
        self.show_draft(cx);
    }

    /// Follows the pointer. With Cmd or Ctrl held, things come off their wires.
    pub(crate) fn carry_over_sheet(&mut self, at: Point, modifiers: Modifiers, cx: &mut Context<Self>) {
        let loose = modifiers.secondary(cx);
        let Some(carried) = &self.drafting.carried else {
            return;
        };
        let place = self.place_for(carried.template.as_ref(), at, cx);
        self.pointer.over = carried.template.as_ref().and_then(|t| self.joined_by(t, at, cx));
        let base = self.drafting.history.schematic();
        let Some(carried) = &mut self.drafting.carried else {
            return;
        };
        carried.at = Some(at);
        let grab = *carried.grab.get_or_insert(at);
        let by = if carried.is_new {
            place - grab
        } else {
            snapped(at - grab, GRID)
        };
        if (by, loose) == (carried.by, carried.loose) {
            return;
        }
        (carried.by, carried.loose) = (by, loose);
        let done = carried.put(base);
        self.shown_or_said(done, cx);
    }

    /// Where something new goes that the pointer has at `at`. A label looks for what it can name.
    fn place_for(&self, template: Option<&Template>, at: Point, cx: &App) -> Point {
        match template {
            Some(Template::Label(_)) => self.click_lands(at, cx).at,
            _ => snapped(at, GRID),
        }
    }

    /// What it would join there.
    fn joined_by(&self, template: &Template, at: Point, cx: &App) -> Option<Thing> {
        let is_label = matches!(template, Template::Label(_));
        self.click_lands(at, cx).joins.filter(|_| is_label).map(Thing::Sheet)
    }

    pub(super) fn shown_or_said(&mut self, done: Result<(), Error>, cx: &mut Context<Self>) {
        match done {
            Ok(()) => self.show_draft(cx),
            Err(why) => self.flash(why.to_string(), cx),
        }
    }

    /// Leaves what is carried where it is now, as one step.
    pub(crate) fn land_on_sheet(&mut self, cx: &mut Context<Self>) {
        let Some(mut carried) = self.drafting.carried.take() else {
            return;
        };
        if let Some(template) = carried.template.clone() {
            return self.put_down(carried, template, cx);
        }
        let items = carried.landed();
        let locked = carried.now.as_ref().map_or(vec![], |now| now.locked.clone());
        carried.outcomes.extend(carried.now.take());
        let change = self.drafting.history.apply_as_one(&carried.outcomes, carried.name);
        self.say_what_stayed(&locked, true, cx);
        if change.is_empty() {
            return self.show_draft(cx);
        }
        self.schematic_edited(&change, cx);
        // New wires that keep things joined are part of the step, but not of what was moved.
        self.selection = self.selection_of(&items);
        if let ([piece, _, ..], Some(_)) = (&items[..], carried.corner) {
            self.select_wire_of(*piece, cx);
        }
        if carried.is_new {
            self.say_placed(&items, cx);
        }
    }

    pub(super) fn say_placed(&mut self, items: &[SheetItem], cx: &mut Context<Self>) {
        let name = self.call_all(&self.each_once(items.to_vec()));
        let is_part = |i: &SheetItem| matches!(i.item, Item::Symbol(_)) && !self.call(*i).starts_with("the ");
        let is_table = matches!(items, [one] if matches!(one.item, Item::Table(_)));
        let next = match (
            items.iter().any(is_part),
            self.keys.text("wire"),
            self.keys.text("update"),
        ) {
            (true, wire, update) if !wire.is_empty() && !update.is_empty() => {
                format!(" {wire}: wire. {update}: update the board.")
            }
            _ if is_table => " Double-click a cell to type.".into(),
            _ => String::new(),
        };
        self.flash(format!("Placed {name}.{next}"), cx);
    }

    /// Gives up what is carried on the sheet. True when there was something.
    pub(crate) fn put_back_on_sheet(&mut self, cx: &mut Context<Self>) -> bool {
        let has_begun = self.end_drawing(false, cx);
        let Some(carried) = self.drafting.carried.take() else {
            return has_begun;
        };
        if matches!(carried.template, Some(Template::Symbol(_) | Template::BusEntry(_))) {
            self.tool = "select";
        }
        // The button may still be down, and drags nothing any more.
        self.drag = self.drag.take().filter(|_| !carried.held);
        self.show_draft(cx);
        true
    }

    /// Draws the sheet as it is now, with what is carried.
    pub(crate) fn show_draft(&mut self, cx: &mut Context<Self>) {
        let scene = self.design.sheets.get(self.sheet).cloned().flatten();
        let now = self.drafting.carried.as_ref().and_then(|c| c.now.as_ref());
        let scene = match (scene, now) {
            (Some(scene), Some(now)) => patched(&scene, &now.schematic, self.sheet),
            (scene, _) => scene,
        };
        self.show_scene(scene, cx);
        cx.notify();
    }

    /// Where the pointer is on the sheet, if it is over it.
    pub(crate) fn pointer_on_sheet(&self) -> Option<Point> {
        self.pointer.spot.filter(|s| s.0 == DrawingId::Sheet).map(|s| s.1)
    }

    fn middle_of_sheet(&self, cx: &Context<Self>) -> Point {
        self.sheet_canvas.read(cx).drawer().eye.middle()
    }

    /// Whether the schematic is on show and can be changed.
    pub(crate) fn can_draft(&self) -> bool {
        !self.design.schematic.instances.is_empty() && self.sheet_active() && self.why_locked().is_none()
    }
}

/// A pin is part of its symbol.
pub(crate) fn whole(item: Item) -> Item {
    match item {
        Item::Pin(n, _) => Item::Symbol(n),
        item => item,
    }
}
