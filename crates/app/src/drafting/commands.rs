//! The commands that edit the schematic: when they can run, what they are called, and what they do.

use std::sync::Arc;

use ecad_edit::{
    Axis, Edge,
    schematic::{Clipboard, Command, Corners, Outcome, References, SheetItem, Wires},
};
use ecad_model::Point;
use ecad_nets::Item;
use gpui::{ClipboardItem, Context, SharedString};

use crate::{
    commands::{COMMANDS, index},
    drafting::{chosen::places, fresh::FAR, in_hand::pivot},
    drawings::schematic::GRID,
    workspace::{Selection, Workspace},
};

const FOLLOW: Wires = Wires::Follow(Corners::Right);

/// The commands that change something about what is selected.
const ON_SELECTION: [&str; 19] = [
    "cut",
    "copy",
    "delete",
    "move",
    "duplicate",
    "saveblock",
    "frameblock",
    "rotate",
    "rotateback",
    "mirror",
    "mirrorup",
    "al-left",
    "al-right",
    "al-top",
    "al-bottom",
    "al-centre",
    "al-middle",
    "al-across",
    "al-down",
];

impl Workspace {
    /// Why a command cannot change the schematic now, in words for the user. `None` when it can.
    pub(crate) fn why_not_drafted(&self, id: &str) -> Option<String> {
        if let Some(why) = self.why_locked() {
            return (id != "undo").then(|| why.into());
        }
        if !self.can_draft() {
            return Some("No schematic open.".into());
        }
        if ON_SELECTION.contains(&id) {
            let least = match id {
                "al-across" | "al-down" => 3,
                _ if id.starts_with("al-") => 2,
                _ => 1,
            };
            let what = ["something", "at least two items", "at least three items"][least - 1];
            let too_few = self.chosen_on_sheets().len() < least;
            return too_few.then(|| format!("Select {what} in the schematic first."));
        }
        let history = self.drafting.history();
        match id {
            "undo" if history.to_undo().is_none() => Some("Nothing to undo in the schematic.".into()),
            "redo" if history.to_redo().is_none() => Some("Nothing to redo in the schematic.".into()),
            "arrange" => self.why_not_act(),
            "repeat" if self.drafting.last.is_none() => Some("Nothing drawn yet to repeat.".into()),
            "side" | "names" | "lock" | "group" | "ungroup" | "refill" | "refillchosen" => {
                Some("Switch to the board first.".into())
            }
            _ => None,
        }
    }

    /// What a command is called now, such as "Undo move".
    pub(crate) fn draft_title(&self, id: &str) -> SharedString {
        let plain = index(id).map_or("", |i| COMMANDS[i].title);
        if id == "arrange" {
            return self.arranging_title().into();
        }
        let history = self.drafting.history();
        let step = match id {
            "undo" => history.to_undo(),
            "redo" => history.to_redo(),
            _ => None,
        };
        step.map_or(plain.into(), |step| format!("{plain} {}", step.to_lowercase()).into())
    }

    /// Runs a command that edits the schematic. False when it is not one.
    pub(crate) fn run_draft(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let items = self.chosen_on_sheets();
        match id {
            "undo" | "redo" => self.step_both(id == "undo", true, cx),
            "copy" => drop(self.copy_from_sheet(&items, cx)),
            "cut" => {
                if self.copy_from_sheet(&items, cx) {
                    self.delete_from_sheet(items, cx);
                }
            }
            "paste" => self.paste_on_sheet(cx),
            "duplicate" => self.duplicate_on_sheet(items, cx),
            "repeat" => self.repeat_last(cx),
            "arrange" => self.arrange_sheet(cx),
            "delete" => self.delete_from_sheet(items, cx),
            "move" => self.carry_on_sheet(self.pointer_on_sheet(), false, cx),
            // Where it stands it comes off its wires, which would be led over each other. Dragged, it keeps them.
            "rotate" | "rotateback" => {
                let about = pivot(self.drafting.history.schematic(), &items, &self.displaced(&items));
                let clockwise = id == "rotateback";
                self.draft(
                    &Command::Turn {
                        items,
                        clockwise,
                        about,
                        wires: Wires::Leave,
                    },
                    cx,
                );
            }
            "mirror" | "mirrorup" => {
                let about = pivot(self.drafting.history.schematic(), &items, &self.displaced(&items));
                let along = if id == "mirror" { Axis::X } else { Axis::Y };
                self.draft(
                    &Command::Mirror {
                        items,
                        along,
                        about,
                        wires: Wires::Leave,
                    },
                    cx,
                );
            }
            "al-across" => self.space_on_sheet(items, Axis::X, cx),
            "al-down" => self.space_on_sheet(items, Axis::Y, cx),
            _ => match edge(id) {
                Some(to) => drop(self.draft(
                    &Command::Align {
                        items,
                        to,
                        wires: FOLLOW,
                    },
                    cx,
                )),
                None => return false,
            },
        }
        true
    }

    /// Moves the selection with the arrow keys. True when there is something to move and it was one of them.
    pub(crate) fn nudge_on_sheet(&mut self, chord: &str, cx: &mut Context<Self>) -> bool {
        let Some([right, down]) = crate::editing::arrow(chord).filter(|_| self.why_not_drafted("move").is_none())
        else {
            return false;
        };
        let command = Command::Move {
            items: self.chosen_on_sheets(),
            by: Point::new(right * GRID, down * GRID),
            wires: FOLLOW,
        };
        self.draft_by_key(&command, cx);
        true
    }

    /// Selects everything on the sheet.
    pub(crate) fn select_all_on_sheet(&mut self, cx: &mut Context<Self>) {
        let all = self.sheet_box(crate::workspace::everywhere(), false, cx);
        self.select(all, true, cx);
    }

    /// True when it was copied.
    fn copy_from_sheet(&mut self, items: &[SheetItem], cx: &mut Context<Self>) -> bool {
        match Clipboard::copy(self.drafting.history.schematic(), self.sheet, items) {
            Ok(copied) => {
                self.drafting.clipboard = Some(Arc::new(copied));
                let (name, paste) = (self.call_all(items), self.keys.text("paste"));
                self.flash(format!("Copied {name}. {paste} to paste."), cx);
                cx.write_to_clipboard(ClipboardItem::new_string(name));
                true
            }
            Err(why) => {
                self.flash(why.to_string(), cx);
                false
            }
        }
    }

    fn paste_on_sheet(&mut self, cx: &mut Context<Self>) {
        // Copying here takes the place of a picture that was copied elsewhere, so one that is there is newer.
        if self.paste_picture(cx) {
            return;
        }
        match self.drafting.clipboard.clone() {
            Some(clipboard) => self.paste_from(clipboard, cx),
            None => self.flash("Nothing copied from a schematic yet.", cx),
        }
    }

    /// Has a copy of things follow the pointer. Its parts get the next free numbers.
    pub(crate) fn paste_from(&mut self, clipboard: Arc<Clipboard>, cx: &mut Context<Self>) {
        let area = clipboard.area();
        let command = Command::Paste {
            clipboard,
            sheet: self.design.schematic.instances[self.sheet].sheet as u32,
            by: FAR,
            references: References::Next,
        };
        self.carry_new_on_sheet(&command, middle(area) + FAR, None, cx);
    }

    fn duplicate_on_sheet(&mut self, items: Vec<SheetItem>, cx: &mut Context<Self>) {
        let area = places(self.drafting.history.schematic(), &items, &[]);
        let command = Command::Duplicate {
            items,
            by: FAR,
            references: References::Next,
        };
        self.carry_new_on_sheet(&command, middle(area) + FAR, None, cx);
    }

    fn delete_from_sheet(&mut self, items: Vec<SheetItem>, cx: &mut Context<Self>) {
        let name = self.call_all(&items);
        let is_part = |i: &SheetItem| matches!(i.item, Item::Symbol(_)) && self.part_of_symbol(*i).is_some();
        let on_board = self.design.has_board && items.iter().any(is_part);
        if self.draft(&Command::Delete { items }, cx).is_none() || self.selection != Selection::Nothing {
            // What stayed because it is locked has been said, and matters more.
            return;
        }
        let update = self.keys.text("update");
        let still = if on_board {
            format!(" Update the board to remove it there too ({update}).")
        } else {
            String::new()
        };
        self.flash(format!("Deleted {name}.{still}"), cx);
    }

    /// Puts things at the same distance from each other, between the first and the last.
    fn space_on_sheet(&mut self, items: Vec<SheetItem>, along: Axis, cx: &mut Context<Self>) {
        let schematic = self.drafting.history.schematic();
        let displaced = self.displaced(&items);
        let far = |item: &SheetItem| {
            let middle = middle(places(schematic, std::slice::from_ref(item), &displaced));
            if along == Axis::X { middle.x } else { middle.y }
        };
        let mut places: Vec<_> = items.iter().map(|item| (far(item), *item)).collect();
        places.sort_unstable();
        let (Some(first), Some(last)) = (places.first().map(|p| p.0), places.last().map(|p| p.0)) else {
            return;
        };
        let count = places.len() as i64 - 1;
        let mut outcomes: Vec<Outcome> = vec![];
        for (n, (place, item)) in (0..).zip(&places) {
            let to = first + (last - first) * n / count.max(1) - place;
            let to = (to + GRID / 2).div_euclid(GRID) * GRID;
            let by = if along == Axis::X {
                Point::new(to, 0)
            } else {
                Point::new(0, to)
            };
            let now = outcomes.iter().try_fold(*item, |i, o| o.change.follow(i));
            let command = Command::Move {
                items: now.into_iter().collect(),
                by,
                wires: FOLLOW,
            };
            match self
                .as_seen(&command)
                .on(outcomes.last().map_or(schematic, |o| &o.schematic))
            {
                Ok(outcome) => outcomes.push(outcome),
                Err(why) => return self.flash(why.to_string(), cx),
            }
        }
        self.draft_as_one(&outcomes, "Space evenly", cx);
    }
}

fn edge(id: &str) -> Option<Edge> {
    Some(match id {
        "al-left" => Edge::Left,
        "al-right" => Edge::Right,
        "al-top" => Edge::Top,
        "al-bottom" => Edge::Bottom,
        "al-centre" => Edge::Centre,
        "al-middle" => Edge::Middle,
        _ => return None,
    })
}

/// The point of the grid nearest to the middle of an area.
fn middle(area: ecad_model::Rect) -> Point {
    let middle = Point::new(area.min.x.midpoint(area.max.x), area.min.y.midpoint(area.max.y));
    crate::editing::places::snapped(middle, GRID)
}
