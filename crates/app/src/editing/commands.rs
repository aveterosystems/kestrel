//! The commands that edit: when they can run, what they are called, and what they do.

use std::sync::Arc;

use ecad_edit::{Axis, Clipboard, Command, Edge, Groups, Item, Pivot, grip};
use ecad_model::{Point, Rect};
use gpui::{Context, SharedString};

use crate::{
    commands::{COMMANDS, index},
    dimensions::count_of,
    drafting::{Mark, Marked},
    drawings::DrawingId,
    refilling::Wanted,
    workspace::{Selection, View, Workspace},
};

/// The commands that change something about what is selected.
const ON_SELECTION: [&str; 22] = [
    "cut",
    "copy",
    "delete",
    "move",
    "duplicate",
    "rotate",
    "rotateback",
    "side",
    "lock",
    "group",
    "ungroup",
    "al-left",
    "al-right",
    "al-top",
    "al-bottom",
    "al-centre",
    "al-middle",
    "al-across",
    "al-down",
    "dnp",
    "nobom",
    "nopos",
];

impl Workspace {
    /// Whether a command changes the board or takes it as it is.
    pub(crate) fn edits(&self, id: &str) -> bool {
        let others = [
            "undo",
            "redo",
            "paste",
            "pastemany",
            "repeat",
            "save",
            "mirror",
            "mirrorup",
            "refill",
            "refillchosen",
            "fanout",
            "auto",
            "autoplace",
            "unroute",
            "placeparts",
            "gather",
            "replicate",
            "layoutblock",
            "placeblock",
            "saveblock",
            "roundcorners",
            "smooth",
            "names",
            "silkscreen",
            "supplyareas",
            "padvias",
            "spokes",
            "arrange",
            "frameblock",
            "resetgrid",
            "resetdrill",
        ];
        ON_SELECTION.contains(&id) || others.contains(&id)
    }

    /// Why a command that edits the board, saves it or makes files of it cannot run now, in words for the user. `None`
    /// when it can, and for every other command.
    pub(crate) fn why_not(&self, id: &str) -> Option<String> {
        if let Some(why) = self.why_not_on_footprint(id).or_else(|| self.why_not_on_symbol(id)) {
            return why;
        }
        if let Some(why) = self.why_not_route(id).or_else(|| self.why_not_outline(id)) {
            return Some(why);
        }
        if id == "layoutblock" {
            return self.why_not_from_block();
        }
        if matches!(id, "placeparts" | "gather" | "replicate") {
            return self.why_not_place_parts(id);
        }
        if let Some(why) = self.why_no_datasheet(id) {
            return Some(why);
        }
        let on_selection = ON_SELECTION.contains(&id);
        if id == "save" {
            return self.why_not_save();
        }
        if id == "update" {
            return self.why_no_update();
        }
        if id == "back" {
            return self.why_no_back();
        }
        if matches!(id, "saveas" | "savecopy") {
            return self.why_not_copy();
        }
        if matches!(id, "setup" | "stack" | "classes" | "rules" | "crosstalk") && self.has_nothing_open() {
            return Some("No project open.".into());
        }
        if id == "export" && !self.design.has_board {
            return Some("No board to export.".into());
        }
        if !self.edits(id) {
            return None;
        }
        if self.sheet_active() {
            return self.why_not_drafted(id);
        }
        if matches!(id, "repeat" | "placeblock" | "saveblock") {
            return Some("Switch to the schematic first.".into());
        }
        if let Some(why) = self.why_locked() {
            return (id != "undo").then(|| why.into());
        }
        if !self.design.has_board {
            return Some("No board open.".into());
        }
        // The loads typed in the Simulate view are steps of the board.
        let steps_here = self.view == View::Simulate && matches!(id, "undo" | "redo");
        if !steps_here && !self.can_edit() {
            return Some("Switch to the board first.".into());
        }
        if matches!(id, "move" | "duplicate" | "paste" | "pastemany") && self.drawing_in_pane(1) != DrawingId::Board {
            return Some("Switch to the 2D board first.".into());
        }
        if on_selection {
            let least = match id {
                "al-across" | "al-down" => 3,
                "group" => 2,
                _ if id.starts_with("al-") => 2,
                _ => 1,
            };
            let what = ["something", "at least two items", "at least three items"][least - 1];
            let too_few = self.selection.things().len() < least;
            return match id {
                "group" if self.is_group() => Some("Already a group.".into()),
                "ungroup" if !self.has_groups() => Some("Select a group on the board first.".into()),
                "dnp" | "nobom" | "nopos" if self.has_mark(Mark::DoNotPlace) == Marked::Nothing => {
                    Some("Select a part on the board first.".into())
                }
                _ => too_few.then(|| format!("Select {what} on the board first.")),
            };
        }
        match id {
            "undo" if self.editing.history.to_undo().is_none() => Some("Nothing to undo.".into()),
            "redo" if self.editing.history.to_redo().is_none() => Some("Nothing to redo.".into()),
            "refill" | "refillchosen" | "spokes" | "padvias" => self.why_not_refill(id).map(Into::into),
            "paste" if self.editing.clipboard.is_none() => Some("Nothing copied yet.".into()),
            "fanout" => self.why_not_fan_out(),
            "roundcorners" => self.why_not_round_corners(),
            "smooth" => self.why_not_smooth(),
            "auto" => self.why_not_autoroute().map(Into::into),
            "resetgrid" | "resetdrill" => self.why_not_reset(id),
            "unroute" => self.why_not_unroute().map(Into::into),
            _ => None,
        }
    }

    /// What a command is called now, such as "Undo move".
    pub(crate) fn command_title(&self, id: &str) -> SharedString {
        if self.sheet_active() {
            return self.draft_title(id);
        }
        let plain = index(id).map_or("", |i| COMMANDS[i].title);
        let history = &self.editing.history;
        let step = match id {
            "undo" => history.to_undo(),
            "redo" => history.to_redo(),
            _ => None,
        };
        if id == "lock" && self.selection.len() > 0 {
            return if self.all_locked() { "Unlock" } else { "Lock" }.into();
        }
        match step {
            Some(step) => format!("{plain} {}", step.to_lowercase()).into(),
            None => plain.into(),
        }
    }

    /// Runs an editing command. False when it is not one.
    pub(crate) fn run_edit(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        match id {
            "placeparts" => self.place_one_by_one(cx),
            "gather" => self.gather_parts(cx),
            _ if self.sheet_active() => return self.run_draft(id, cx),
            _ => return self.run_board_edit(id, cx),
        }
        true
    }

    fn run_board_edit(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let items = self.selection.things();
        match id {
            "undo" | "redo" => self.step_both(id == "undo", false, cx),
            "copy" => self.copy_things(cx),
            "cut" => {
                self.copy_things(cx);
                self.delete_things(cx);
            }
            "paste" => self.paste(cx),
            "duplicate" => {
                let by = Point::ZERO;
                let command = Command::Duplicate { items, by };
                self.carry_new(&command, command.name(), self.pointer_on_board(), cx);
            }
            "delete" => self.delete_things(cx),
            "move" => self.carry_selection(cx),
            "rotate" => self.rotate(90., cx),
            "rotateback" => self.rotate(-90., cx),
            "side" => {
                let about = self.pivot(&items);
                self.edit(&Command::TurnOver { items, about }, cx);
            }
            "names" => self.place_names(cx),
            "lock" => self.lock_things(cx),
            "group" => drop(self.edit(&Command::Group { items }, cx)),
            "ungroup" => drop(self.edit(&Command::Ungroup { items }, cx)),
            "refill" => self.refill(Wanted::All, cx),
            "refillchosen" => {
                if let Some(chosen) = self.chosen_areas() {
                    self.refill(chosen, cx);
                }
            }
            "al-across" | "al-down" => {
                let along = if id == "al-across" { Axis::X } else { Axis::Y };
                self.edit(&Command::Space { items, along }, cx);
            }
            _ => match edge(id, self.board_shows.flipped) {
                Some(to) => drop(self.edit(&Command::Align { items, to }, cx)),
                None => return false,
            },
        }
        true
    }

    /// Moves the selection with the arrow keys. True when there is something to move and it was one of them.
    pub(crate) fn nudge_key(&mut self, chord: &str, cx: &mut Context<Self>) -> bool {
        let Some(way) = arrow(chord) else { return false };
        let can = self.why_not("move").is_none();
        if can {
            self.nudge(way, cx);
        }
        can
    }

    /// Moves the selection by some steps of the grid, to the right and down as it is seen.
    fn nudge(&mut self, [right, down]: [i64; 2], cx: &mut Context<Self>) {
        let grid = self.grid().step;
        let right = if self.board_shows.flipped { -right } else { right };
        let by = Point::new(right * grid, down * grid);
        let items = self.selection.things();
        self.edit_by_key(&Command::Move { items, by }, cx);
    }

    fn rotate(&mut self, angle: f64, cx: &mut Context<Self>) {
        let items = self.selection.things();
        let about = self.pivot(&items);
        // The same way round as it is seen, from below as well.
        let angle = if self.board_shows.flipped { -angle } else { angle };
        self.edit(&Command::Rotate { items, angle, about }, cx);
    }

    /// One thing turns about itself, and several about a point of the grid in the middle of their places. So what
    /// was on the grid stays on it.
    fn pivot(&self, items: &[Item]) -> Pivot {
        if items.len() == 1 {
            return Pivot::Each;
        }
        let places = items.iter().map(|&i| grip(&self.design.board, i));
        Pivot::Point(self.on_grid(middle(Rect::around(places))))
    }

    fn copy_things(&mut self, cx: &mut Context<Self>) {
        let things = self.selection.things();
        match Clipboard::copy(self.editing.history.board(), &things) {
            Ok(copied) => {
                self.editing.clipboard = Some(Arc::new(copied));
                let what = count(count_of(&self.design.board, &things));
                self.flash(format!("Copied {what}."), cx);
            }
            Err(why) => self.flash(why.to_string(), cx),
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(clipboard) = self.editing.clipboard.clone() else {
            return;
        };
        let middle = middle(clipboard.area());
        let by = Point::ZERO;
        let command = Command::Paste { clipboard, by };
        self.carry_new(&command, command.name(), Some(middle), cx);
        let at = self
            .pointer_on_board()
            .unwrap_or_else(|| self.board_canvas.read(cx).drawer().eye.middle());
        self.carry_to(at, gpui::Modifiers::default(), cx);
    }

    fn delete_things(&mut self, cx: &mut Context<Self>) {
        let items = self.selection.things();
        let before = self.design.board.clone();
        let Some(change) = self.edit(&Command::Delete { items }, cx) else {
            return;
        };
        let copper = |i: &Item| matches!(i, Item::Track(_) | Item::Via(_) | Item::Zone(_));
        let n = count_of(&before, &change.removed);
        // What stayed because it is locked has been said, and matters more.
        if self.selection == Selection::Nothing {
            let note = match n {
                1 => "Deleted.".to_owned(),
                _ if change.removed.iter().all(copper) => format!("Deleted {n} pieces of copper."),
                _ => format!("Deleted {n} things."),
            };
            self.flash(note, cx);
        }
    }

    /// Locks everything that is selected, or unlocks it if all of it is locked.
    fn lock_things(&mut self, cx: &mut Context<Self>) {
        let items = self.selection.things();
        let locked = !self.all_locked();
        let n = count_of(&self.design.board, &items);
        let name = super::steps::name_of(&self.design, items[0]);
        if self.edit(&Command::Lock { items, locked }, cx).is_some() {
            let what = if locked { "locked" } else { "unlocked" };
            let note = if self.is_group() {
                format!("The group is {what}.")
            } else if n == 1 {
                format!("{name} is {what}.")
            } else {
                format!("{n} things {what}.")
            };
            self.flash(note, cx);
        }
    }

    /// Whether all that is selected is locked already.
    pub(crate) fn all_locked(&self) -> bool {
        let things = self.selection.things();
        let groups = Groups::on(&self.design.board);
        !things.is_empty() && things.iter().all(|i| groups.is_locked(*i))
    }
}

/// How many steps of the grid an arrow key goes to the right and down.
pub(crate) fn arrow(chord: &str) -> Option<[i64; 2]> {
    // Altium's own keys for this are those with Ctrl.
    let key = chord.strip_prefix("Ctrl+").unwrap_or(chord);
    let (steps, key) = key.strip_prefix("Shift+").map_or((1, key), |k| (10, k));
    Some(match key {
        "Left" => [-steps, 0],
        "Right" => [steps, 0],
        "Up" => [0, -steps],
        "Down" => [0, steps],
        _ => return None,
    })
}

/// The edge a command lines things up by. From below, left and right change places.
fn edge(id: &str, flipped: bool) -> Option<Edge> {
    Some(match id {
        "al-left" if flipped => Edge::Right,
        "al-right" if flipped => Edge::Left,
        "al-left" => Edge::Left,
        "al-right" => Edge::Right,
        "al-top" => Edge::Top,
        "al-bottom" => Edge::Bottom,
        "al-centre" => Edge::Centre,
        "al-middle" => Edge::Middle,
        _ => return None,
    })
}

pub(super) fn middle(area: Rect) -> Point {
    Point::new((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2)
}

fn count(n: usize) -> String {
    if n == 1 {
        "one item".into()
    } else {
        format!("{n} things")
    }
}
