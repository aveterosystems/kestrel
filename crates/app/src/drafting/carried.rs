//! What goes with the pointer on a sheet, and the schematic with that on it.

use ecad_edit::schematic::{Command, Corners, Error, Outcome, SheetItem, Wires};
use ecad_model::{Point, Schematic};

use crate::drafting::{fresh::Template, seen::from_places};

/// What goes with the pointer.
pub(crate) struct Carried {
    /// By the numbers of the schematic they are on now, which has whatever is new.
    pub(super) items: Vec<SheetItem>,
    /// The texts among them that were seen so far from their places when they were picked up.
    pub(super) displaced: Vec<(SheetItem, Point)>,
    /// They are a wire of which only this corner goes along, with a piece that ends there.
    pub(super) corner: Option<(SheetItem, Point)>,
    /// What has already happened to them, each from the schematic of the one before.
    pub(super) outcomes: Vec<Outcome>,
    /// What the step will be called.
    pub(super) name: &'static str,
    /// Where the pointer took hold of them. `None` until it is over the sheet.
    pub(super) grab: Option<Point>,
    /// Where the pointer was last.
    pub(super) at: Option<Point>,
    /// How far they are from their place.
    pub by: Point,
    /// They stay with the pointer only as long as its button is down.
    pub held: bool,
    /// They come off their wires.
    pub(super) loose: bool,
    /// They are not on the schematic yet.
    pub is_new: bool,
    /// What it is made from anew where it is put down, if another one follows then.
    pub template: Option<Template>,
    /// The schematic with them where they are now.
    pub(super) now: Option<Outcome>,
}

impl Carried {
    /// What can be done with it, in words for the user.
    pub(crate) fn note(&self) -> &'static str {
        match self.template {
            Some(Template::Label(_)) => "Click a wire to label it. Tab: rename. Space: rotate. Esc: stop.",
            Some(Template::BusEntry(_)) => "Click to place. Space: rotate. Esc: stop.",
            _ => "Click to place. Space: rotate. X/Y: mirror. Esc: stop.",
        }
    }

    pub(super) fn schematic<'a>(&'a self, base: &'a Schematic) -> &'a Schematic {
        self.outcomes.last().map_or(base, |o| &o.schematic)
    }

    /// The texts that are still to go from where they are seen. The first thing that happens to them takes them there.
    pub(super) fn displaced(&self) -> &[(SheetItem, Point)] {
        if self.outcomes.is_empty() { &self.displaced } else { &[] }
    }

    pub(super) fn wires(&self) -> Wires {
        if self.loose || self.is_new {
            Wires::Leave
        } else {
            Wires::Follow(Corners::Right)
        }
    }

    /// Works out the schematic with them where they are now.
    pub(super) fn put(&mut self, base: &Schematic) -> Result<(), Error> {
        if let Some((wire, at)) = self.corner {
            self.now = Some(Command::MoveCorner { wire, at, by: self.by }.on(base)?);
            return Ok(());
        }
        let shift = Command::Move {
            items: self.items.clone(),
            by: self.by,
            wires: self.wires(),
        };
        self.now = Some(from_places(self.displaced().to_vec(), shift).on(self.schematic(base))?);
        Ok(())
    }

    /// Does something else to them, such as turning them, before they go where the pointer is.
    pub(super) fn change(&mut self, base: &Schematic, command: Command) -> Result<(), Error> {
        let command = from_places(self.displaced().to_vec(), command);
        let outcome = command.on(self.schematic(base))?;
        self.items = self.items.iter().filter_map(|i| outcome.change.follow(*i)).collect();
        self.outcomes.push(outcome);
        self.put(base)
    }

    /// Their numbers on the schematic with them where they are now.
    pub(super) fn landed(&self) -> Vec<SheetItem> {
        let follow = |i: &SheetItem| self.now.as_ref().map_or(Some(*i), |now| now.change.follow(*i));
        self.items.iter().filter_map(follow).collect()
    }
}
