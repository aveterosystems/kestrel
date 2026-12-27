//! The keys that work while something goes with the pointer, and turning it on the way.

use ecad_edit::{
    Axis,
    schematic::{Command, Error, Pivot, SheetItem, Wires},
};
use ecad_model::{Point, Schematic};
use gpui::{Context, Window};

use crate::{
    drafting::chosen::places, drawings::schematic::GRID, editing::places::snapped, keys::Press, workspace::Workspace,
};

impl Workspace {
    /// A key while something is carried. True when it was one that means something then.
    pub(crate) fn carry_key_on_sheet(&mut self, chord: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.drafting.carried.is_none() {
            return false;
        }
        let bound = match self.keys.press(None, chord, |c| self.applies_here(c)) {
            Press::Run(id) => id,
            _ => "",
        };
        match (chord, bound) {
            ("Escape", _) => self.put_back(cx),
            ("Tab", _) => return self.rename_carried(window, cx),
            ("Enter", _) => {
                self.land_on_sheet(cx);
                self.end_drag(false, window, cx);
            }
            ("Space", _) | (_, "rotate") => self.turn_in_hand(false, cx),
            ("Shift+Space", _) | (_, "rotateback") => self.turn_in_hand(true, cx),
            ("X", _) | (_, "mirror") => self.mirror_in_hand(Axis::X, cx),
            ("Y", _) | (_, "mirrorup") => self.mirror_in_hand(Axis::Y, cx),
            _ => return false,
        }
        true
    }

    fn turn_in_hand(&mut self, clockwise: bool, cx: &mut Context<Self>) {
        self.change_in_hand(cx, |items, about, wires| Command::Turn {
            items,
            clockwise,
            about,
            wires,
        });
    }

    fn mirror_in_hand(&mut self, along: Axis, cx: &mut Context<Self>) {
        self.change_in_hand(cx, |items, about, wires| Command::Mirror {
            items,
            along,
            about,
            wires,
        });
    }

    /// What is new and still with the pointer, and the schematic it is on.
    pub(crate) fn new_in_hand(&self) -> Option<(&Schematic, &[SheetItem])> {
        let carried = self.drafting.carried.as_ref().filter(|carried| carried.is_new)?;
        Some((carried.schematic(self.drafting.history.schematic()), &carried.items))
    }

    /// Does something to it, such as giving it another size.
    pub(crate) fn do_in_hand(&mut self, command: Command, cx: &mut Context<Self>) -> Result<(), Error> {
        let base = self.drafting.history.schematic();
        if let Some(carried) = &mut self.drafting.carried {
            carried.change(base, command)?;
        }
        self.show_draft(cx);
        Ok(())
    }

    fn change_in_hand(
        &mut self,
        cx: &mut Context<Self>,
        command: impl FnOnce(Vec<SheetItem>, Pivot, Wires) -> Command,
    ) {
        // A corner has nothing to turn.
        let Some(carried) = self.drafting.carried.as_ref().filter(|c| c.corner.is_none()) else {
            return;
        };
        let base = self.drafting.history.schematic();
        let about = match carried.grab.filter(|_| carried.is_new) {
            Some(place) => Pivot::Point(place),
            None => pivot(carried.schematic(base), &carried.items, carried.displaced()),
        };
        let command = command(carried.items.clone(), about, carried.wires());
        let base = self.drafting.history.schematic();
        let done = self
            .drafting
            .carried
            .as_mut()
            .map_or(Ok(()), |c| c.change(base, command));
        self.shown_or_said(done, cx);
    }
}

/// One thing turns about itself, and several about a point of the grid in the middle of their places. So what was on
/// the grid stays on it.
pub(super) fn pivot(schematic: &Schematic, items: &[SheetItem], displaced: &[(SheetItem, Point)]) -> Pivot {
    if items.len() == 1 {
        return Pivot::Each;
    }
    let area = places(schematic, items, displaced);
    let middle = Point::new(area.min.x.midpoint(area.max.x), area.min.y.midpoint(area.max.y));
    Pivot::Point(snapped(middle, GRID))
}
