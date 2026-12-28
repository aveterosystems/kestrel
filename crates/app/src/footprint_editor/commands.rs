//! The commands of the window as they work in the footprint editor, and those that open it.

use ecad_edit::footprint::{Command, Item, first_point};
use ecad_model::{Point, Rect, mm};
use gpui::{Context, Window};

use crate::{
    commands::{COMMANDS, Place, index},
    editing::places::snapped,
    footprint_editor::{FOOTPRINT_TOOLS, picture::extent},
    making::Making,
    workspace::{View, Workspace},
};

/// The commands that do something of their own while the footprint editor is in front.
const OWN: [&str; 12] = [
    "undo",
    "redo",
    "delete",
    "all",
    "none",
    "rotate",
    "duplicate",
    "save",
    "saveas",
    "fit",
    "d2",
    "d3",
];

impl Workspace {
    /// Whether the footprint editor is open and in front.
    pub(crate) fn in_footprint(&self) -> bool {
        self.view == View::Footprint && self.footprint.open.is_some()
    }

    /// Where the menus are for: the footprint editor, the schematic or the board.
    pub(crate) fn menu_place(&self) -> Place {
        match () {
            _ if self.in_footprint() => Place::Footprint,
            _ if self.in_symbol() => Place::Symbol,
            _ if self.sheet_active() => Place::Schematic,
            _ => Place::Board,
        }
    }

    /// Runs a command that opens the footprint editor, or one of those that work there. False for any other.
    pub(crate) fn run_on_footprint(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let opens = matches!(id, "newfp" | "packagefp" | "openfp" | "editfp" | "fp-close");
        let own = OWN.contains(&id) || FOOTPRINT_TOOLS.contains(&id);
        let refused = self.why_not_on_footprint(id).flatten().filter(|_| !own);
        if !opens && !(self.in_footprint() && (own || refused.is_some())) {
            return false;
        }
        self.close_overlays(window, cx);
        match id {
            "newfp" => self.new_footprint(window, cx),
            "packagefp" => self.open_making(Making::Footprint, window, cx),
            "openfp" => self.ask_for_footprint_file(window, cx),
            "editfp" => self.edit_chosen_footprint(window, cx),
            "fp-close" => self.close_footprint(window, cx),
            _ if FOOTPRINT_TOOLS.contains(&id) => {
                if id != "select" {
                    self.show_body(false, cx);
                }
                self.take_tool(id, window, cx);
                if let Some(editor) = self.footprint.open.as_deref_mut() {
                    (editor.points, editor.pointing.measured) = (vec![], None);
                }
            }
            _ if own => self.run_own(id, window, cx),
            _ => self.flash(refused.unwrap_or_default(), cx),
        }
        cx.notify();
        true
    }

    /// Why a command cannot be used in the footprint editor. `None` when the footprint editor has nothing to say
    /// about it, and `Some(None)` when it can be used.
    pub(crate) fn why_not_on_footprint(&self, id: &str) -> Option<Option<String>> {
        if !self.in_footprint() {
            return None;
        }
        let editor = self.footprint.open.as_deref()?;
        let place = index(id).map(|i| COMMANDS[i].place);
        Some(match id {
            "delete" | "duplicate" if self.body_part_on_show().is_some() => None,
            "delete" | "rotate" | "duplicate" if editor.selection.is_empty() => Some("Select something first.".into()),
            "undo" if editor.history.to_undo().is_none() => Some("Nothing to undo.".into()),
            "redo" if editor.history.to_redo().is_none() => Some("Nothing to redo.".into()),
            _ if OWN.contains(&id) || FOOTPRINT_TOOLS.contains(&id) || place == Some(Place::Footprint) => None,
            _ if self.edits(id) || place == Some(Place::Board) => Some("Switch to the board first.".into()),
            _ => return None,
        })
    }

    fn run_own(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Some(why)) = self.why_not_on_footprint(id) {
            return self.flash(why, cx);
        }
        match id {
            "d2" | "d3" => return self.show_body(id == "d3", cx),
            "fit" if self.is_body_shown() => return self.fit_body(cx),
            "all" => self.show_body(false, cx),
            "delete" | "duplicate" if let Some(part) = self.body_part_on_show() => {
                return self.copy_or_remove(id == "duplicate", part, cx);
            }
            _ => {}
        }
        let grid = self.grid_step();
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let items = editor.selection.clone();
        let command = match id {
            "undo" | "redo" => return self.step_footprint(id == "undo", cx),
            "save" => return self.save_footprint(window, cx),
            "saveas" => return self.save_footprint_as(window, cx),
            "all" => return editor.selection = every_item(editor.history.footprint()),
            "none" => return editor.selection.clear(),
            "fit" => {
                let area = extent(&editor.on_show(), editor.history.layers());
                return editor.canvas.update(cx, |canvas, cx| {
                    let eye = &mut canvas.change(cx).eye;
                    eye.reaches(area);
                    eye.fit();
                });
            }
            "delete" => Command::Delete { items },
            "duplicate" => Command::Duplicate {
                items,
                by: Point::new(mm(1.), mm(1.)),
            },
            _ => {
                let about = snapped(middle(editor.history.footprint(), &items), grid);
                Command::Rotate {
                    items,
                    angle: 90.,
                    about,
                }
            }
        };
        self.edit_footprint_with(&command, cx);
    }

    /// Opens the footprint of the part selected on the board, or of the part on show in the part browser.
    fn edit_chosen_footprint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on_board = match self.selected_parts()[..] {
            [part] => self.design.board.footprints.get(part).map(|f| f.library.to_string()),
            _ => None,
        };
        match on_board.or_else(|| self.footprint_in_browser()) {
            Some(name) => self.edit_footprint(name, window, cx),
            None => self.flash("Select a part on the board first.", cx),
        }
    }
}

/// Everything in a footprint that can be selected.
pub(super) fn every_item(f: &ecad_model::Footprint) -> Vec<Item> {
    let pads = (0..f.pads.len() as u32).map(Item::Pad);
    let shapes = (0..f.shapes.len() as u32).map(Item::Shape);
    let texts = (0..f.texts.len() as u32).map(Item::Text);
    let drawn = f
        .properties
        .iter()
        .zip(0..)
        .filter(|(p, _)| p.text.as_ref().is_some_and(|t| t.visible));
    pads.chain(shapes)
        .chain(texts)
        .chain(drawn.map(|(_, n)| Item::Property(n)))
        .collect()
}

/// The middle of the places of some things, which they turn about.
fn middle(f: &ecad_model::Footprint, items: &[Item]) -> Point {
    let place = |item: &Item| match *item {
        Item::Pad(n) => f.pads.get(n as usize).map(|p| p.at),
        Item::Shape(n) => f.shapes.get(n as usize).map(|s| first_point(&s.kind)),
        Item::Text(n) => f.texts.get(n as usize).map(|t| t.at),
        Item::Property(n) => f.properties.get(n as usize)?.text.as_ref().map(|t| t.at),
    };
    let area = Rect::around(items.iter().filter_map(place));
    if area.is_empty() {
        return Point::ZERO;
    }
    Point::new((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2)
}

impl Workspace {
    /// Esc ends what is being drawn, then puts the tool away, then selects nothing.
    pub(crate) fn footprint_escape(&mut self, cx: &mut Context<Self>) {
        let tool = self.tool;
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        if !editor.points.is_empty() || editor.pointing.measured.is_some() {
            (editor.points, editor.pointing.measured) = (vec![], None);
        } else if tool != "select" {
            self.put_tool_away(cx);
        } else {
            editor.selection.clear();
        }
        cx.notify();
    }

    /// The arrows move what is selected by a step of the grid, or else the view. True when the key was one of those.
    pub(crate) fn footprint_key(&mut self, chord: &str, cx: &mut Context<Self>) -> bool {
        let step = self.grid_step();
        let way = match chord.trim_start_matches("Shift+") {
            "Left" => Point::new(-1, 0),
            "Right" => Point::new(1, 0),
            "Up" => Point::new(0, -1),
            "Down" => Point::new(0, 1),
            "PageUp" | "PageDown" => {
                let by = if chord == "PageUp" { 1.25 } else { 0.8 };
                let middle = self.sliding.drawn.panes[1];
                let at = [f64::from(middle.w) / 2., f64::from(middle.h) / 2.];
                self.move_part_view::<super::FootprintEditor>(cx, |eye| eye.notch(at, by));
                return true;
            }
            _ => return false,
        };
        let far = if chord.starts_with("Shift+") { 10 } else { 1 };
        let items = self
            .footprint
            .open
            .as_deref()
            .map(|e| e.selection.clone())
            .unwrap_or_default();
        if items.is_empty() {
            let by = [-way.x as f64 * 40., -way.y as f64 * 40.];
            self.move_part_view::<super::FootprintEditor>(cx, |eye| eye.pan(by));
        } else {
            let by = Point::new(way.x * step * far, way.y * step * far);
            self.edit_footprint_with(&Command::Move { items, by }, cx);
        }
        true
    }
}
