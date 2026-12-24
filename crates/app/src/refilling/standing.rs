//! How the areas stand.

use ecad_edit::Item;

use super::Wanted;
use crate::workspace::Workspace;

impl Workspace {
    /// Whether the board has any areas to fill.
    pub(crate) fn has_areas(&self) -> bool {
        let board = self.editing.history().board();
        let in_footprints = board.footprints.iter().flat_map(|footprint| &footprint.zones);
        board
            .zones
            .iter()
            .chain(in_footprints)
            .any(|zone| zone.keepout.is_none())
    }

    /// Whether the areas still have the copper from before the last change.
    pub(crate) fn areas_are_old(&self) -> bool {
        !self.editing.history().is_filled() && self.has_areas()
    }

    /// Why areas cannot be filled on this board, whatever is asked for.
    pub(super) fn why_not_fill(&self) -> Option<String> {
        let demands = &self.design.demands;
        if let Err(why) = &demands.board {
            return Some(why.clone());
        }
        // Copper could run into what is missing.
        let is_damaged = demands.unread.iter().any(|note| note.starts_with("Board: "));
        is_damaged.then(|| "Some of what is on the board could not be read.".to_owned())
    }

    /// What the status bar says about the areas. Nothing when all is well.
    pub(crate) fn areas_status(&self) -> Option<String> {
        if self.will_refill() {
            let percent = self.refilling.running.as_ref()?.percent?;
            return Some(format!("Filling areas {percent}%"));
        }
        self.areas_are_old().then(|| "Areas out of date".to_owned())
    }

    /// Why a command about filling cannot run now.
    pub(crate) fn why_not_refill(&self, id: &str) -> Option<&'static str> {
        match id {
            _ if !self.has_areas() => Some("There are no copper areas on this board."),
            "refillchosen" => self.chosen_areas().is_none().then_some("Select a copper area first."),
            _ => None,
        }
    }

    /// The areas that are selected, and the parts with areas of their own.
    pub(crate) fn chosen_areas(&self) -> Option<Wanted> {
        let board = &self.design.board;
        let has_area = |item: &Item| match *item {
            Item::Zone(n) => board.zones.get(n as usize).is_some_and(|z| z.keepout.is_none()),
            Item::Footprint(n) => {
                let footprint = board.footprints.get(n as usize);
                footprint.is_some_and(|f| f.zones.iter().any(|z| z.keepout.is_none()))
            }
            _ => false,
        };
        let chosen: Vec<Item> = self.selection.things().into_iter().filter(has_area).collect();
        (!chosen.is_empty()).then_some(Wanted::Chosen(chosen))
    }
}
