//! The commands of the window as they work in the symbol editor, and those that open it.

use ecad_edit::symbol::{Command, Item};
use ecad_model::{Point, Rect, SymbolDef};
use ecad_nets::Item as Drawn;
use gpui::{Context, Window};

use crate::{
    commands::{COMMANDS, Place, index},
    editing::places::snapped,
    making::Making,
    symbol_editor::{SYMBOL_TOOLS, picture::extent},
    workspace::{Selection, View, Workspace},
};

/// The commands that do something of their own while the symbol editor is in front.
const OWN: [&str; 10] = [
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
];

impl Workspace {
    /// Whether the symbol editor is open and in front.
    pub(crate) fn in_symbol(&self) -> bool {
        self.view == View::Symbol && self.symbol.open.is_some()
    }

    /// Runs a command that opens the symbol editor, or one of those that work there. False for any other.
    pub(crate) fn run_on_symbol(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let opens = matches!(id, "newsym" | "pinssym" | "opensym" | "editsym" | "sym-close");
        let own = OWN.contains(&id) || SYMBOL_TOOLS.contains(&id);
        let refused = self.why_not_on_symbol(id).flatten().filter(|_| !own);
        if !opens && !(self.in_symbol() && (own || refused.is_some())) {
            return false;
        }
        self.close_overlays(window, cx);
        match id {
            "newsym" => self.new_symbol(window, cx),
            "pinssym" => self.open_making(Making::Symbol, window, cx),
            "opensym" => self.ask_for_symbol_file(window, cx),
            "editsym" => self.edit_chosen_symbol(window, cx),
            "sym-close" => self.close_symbol(window, cx),
            _ if SYMBOL_TOOLS.contains(&id) => {
                self.take_tool(id, window, cx);
                if let Some(editor) = self.symbol.open.as_deref_mut() {
                    (editor.points, editor.pointing.measured) = (vec![], None);
                }
            }
            _ if own => self.run_own_on_symbol(id, window, cx),
            _ => self.flash(refused.unwrap_or_default(), cx),
        }
        cx.notify();
        true
    }

    /// Why a command cannot be used in the symbol editor. `None` when the symbol editor has nothing to say about it,
    /// and `Some(None)` when it can be used.
    pub(crate) fn why_not_on_symbol(&self, id: &str) -> Option<Option<String>> {
        if !self.in_symbol() {
            return None;
        }
        let editor = self.symbol.open.as_deref()?;
        let place = index(id).map(|i| COMMANDS[i].place);
        Some(match id {
            "delete" | "rotate" | "duplicate" if editor.selection.is_empty() => Some("Select something first.".into()),
            "undo" if editor.history.to_undo().is_none() => Some("Nothing to undo.".into()),
            "redo" if editor.history.to_redo().is_none() => Some("Nothing to redo.".into()),
            _ if OWN.contains(&id) || SYMBOL_TOOLS.contains(&id) || place == Some(Place::Symbol) => None,
            _ if self.edits(id) || matches!(place, Some(Place::Schematic | Place::Board)) => {
                Some("Switch to the schematic first.".into())
            }
            _ => return None,
        })
    }

    fn run_own_on_symbol(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Some(why)) = self.why_not_on_symbol(id) {
            return self.flash(why, cx);
        }
        let Some(editor) = self.symbol.open.as_deref_mut() else {
            return;
        };
        let items = editor.selection.clone();
        let command = match id {
            "undo" | "redo" => return self.step_symbol(id == "undo", cx),
            "save" => return self.save_symbol(window, cx),
            "saveas" => return self.save_symbol_as(window, cx),
            "all" => return editor.selection = editor.shown().every_item(editor.history.symbol()),
            "none" => return editor.selection.clear(),
            "fit" => {
                let area = extent(&editor.on_show());
                return editor.canvas.update(cx, |canvas, cx| canvas.change(cx).eye.show(area));
            }
            "delete" => Command::Delete { items },
            "duplicate" => Command::Duplicate {
                items,
                by: Point::new(editor.grid * 2, editor.grid * 2),
            },
            _ => {
                let about = snapped(middle(editor.history.symbol(), &items), editor.grid);
                Command::Rotate { items, about }
            }
        };
        self.edit_symbol_with(&command, cx);
    }

    /// Opens the symbol of the one selected on the schematic, or of the part on show in the part browser.
    fn edit_chosen_symbol(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.placed_symbol_id().or_else(|| self.symbol_in_browser()) {
            Some(id) => self.edit_symbol(id, window, cx),
            None => self.flash("Select a part or its symbol first.", cx),
        }
    }

    /// The library and name of the one symbol selected on the schematic, or of that of the one part on the board.
    pub(crate) fn placed_symbol_id(&self) -> Option<String> {
        if let Selection::Parts(parts) = &self.selection {
            let [part] = parts[..] else { return None };
            let reference = self.design.board.footprints.get(part)?.reference();
            return Some(self.design.symbol_of_part(reference)?.id.to_string());
        }
        let Selection::Drawn(list) = &self.selection else {
            return None;
        };
        let [(at, Drawn::Symbol(n) | Drawn::Pin(n, _) | Drawn::Field(n, _))] = list[..] else {
            return None;
        };
        let schematic = &self.design.schematic;
        let sheet = schematic.sheets.get(schematic.instances.get(at as usize)?.sheet)?;
        Some(sheet.symbols.get(n as usize)?.id.to_string())
    }
}

/// The middle of the places of some things, which they turn about.
fn middle(s: &SymbolDef, items: &[Item]) -> Point {
    let unit = |u: u32| s.units.get(u as usize);
    let place = |item: &Item| match *item {
        Item::Pin(u, k) => unit(u)?.pins.get(k as usize).map(|p| p.at),
        Item::Shape(u, k) => unit(u)?
            .shapes
            .get(k as usize)
            .map(|s| ecad_edit::footprint::first_point(&s.kind)),
        Item::Text(u, k) => unit(u)?.texts.get(k as usize).map(|t| t.at),
        Item::Field(k) => s.properties.get(k as usize).map(|f| f.text.at),
    };
    let area = Rect::around(items.iter().filter_map(place));
    if area.is_empty() {
        return Point::ZERO;
    }
    Point::new((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2)
}

impl Workspace {
    /// Esc ends what is being drawn, then puts the tool away, then selects nothing.
    pub(crate) fn symbol_escape(&mut self, cx: &mut Context<Self>) {
        let tool = self.tool;
        let Some(editor) = self.symbol.open.as_deref_mut() else {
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
    pub(crate) fn symbol_key(&mut self, chord: &str, cx: &mut Context<Self>) -> bool {
        let way = match chord.trim_start_matches("Shift+") {
            "Left" => Point::new(-1, 0),
            "Right" => Point::new(1, 0),
            "Up" => Point::new(0, -1),
            "Down" => Point::new(0, 1),
            "PageUp" | "PageDown" => {
                let by = if chord == "PageUp" { 1.25 } else { 0.8 };
                let middle = self.sliding.drawn.panes[1];
                let at = [f64::from(middle.w) / 2., f64::from(middle.h) / 2.];
                self.move_part_view::<super::SymbolEditor>(cx, |eye| eye.notch(at, by));
                return true;
            }
            _ => return false,
        };
        let far = if chord.starts_with("Shift+") { 10 } else { 1 };
        let (items, grid) = self
            .symbol
            .open
            .as_deref()
            .map(|e| (e.selection.clone(), e.grid))
            .unwrap_or_default();
        if items.is_empty() {
            let by = [-way.x as f64 * 40., -way.y as f64 * 40.];
            self.move_part_view::<super::SymbolEditor>(cx, |eye| eye.pan(by));
        } else {
            let by = Point::new(way.x * grid * far, way.y * grid * far);
            self.edit_symbol_with(&Command::Move { items, by }, cx);
        }
        true
    }
}
