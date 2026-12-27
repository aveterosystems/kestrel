//! What happens when a key is pressed in the window, and when a shortcut is changed.

use std::{rc::Rc, time::Instant};

use gpui::{
    Action, Context, Focusable, KeyBinding, KeyBindingContextPredicate, KeyContext, Keystroke, KeystrokeEvent, Task,
    Window,
};
use gpui_base::input;

use crate::{
    commands::Run,
    keys::{Changed, Press, chord, show},
    widgets::ms,
    workspace::{Selection, Workspace},
};

/// The first keys of a shortcut that has more to come.
pub(crate) struct HeldKeys {
    pub keys: String,
    pub since: Instant,
    /// Lets go of them when nothing follows.
    _timer: Task<()>,
}

impl Workspace {
    /// True when the key was used here and should go no further.
    pub(crate) fn key_pressed(&mut self, e: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let keystroke = &e.keystroke;
        let plain = !keystroke.modifiers.modified();
        let by_tab = keystroke.key == "tab";
        if self.by_tab != by_tab {
            self.by_tab = by_tab;
            cx.notify();
        }
        if self.capture.is_some() {
            self.capture_key(chord(keystroke), cx);
            return true;
        }
        // What goes with the pointer can have boxes in the properties, and those get what is typed in them.
        let types = typing(&e.context_stack);
        if !types
            && self.editing.carried.is_some()
            && let Some(chord) = chord(keystroke)
            && self.carry_key(&chord, window, cx)
        {
            return true;
        }
        if !types
            && self.drafting.carried.is_some()
            && let Some(chord) = chord(keystroke)
            && self.carry_key_on_sheet(&chord, window, cx)
        {
            return true;
        }
        if self.drag.is_some() && keystroke.key == "escape" {
            self.end_drag(false, window, cx);
            return true;
        }
        if self.overlay.as_ref().is_some_and(|o| o.closing.is_none()) {
            return self.overlay_key(keystroke, window, cx);
        }
        if types {
            // Escape and Tab leave the box; the box and the system's own shortcuts get the rest.
            if keystroke.key == "escape" && plain {
                if self.close_name_box(window, cx) || self.leave_find_text(window, cx) {
                    return true;
                }
                if self.inputs.browse.read(cx).focus_handle(cx).is_focused(window) {
                    self.close_search(window, cx);
                    return true;
                }
                self.forget_typed(window, cx);
                self.focus.focus(window, cx);
                return true;
            }
            let modifiers = keystroke.modifiers;
            let is_tab = by_tab && !(modifiers.control || modifiers.platform || modifiers.alt);
            if is_tab && self.tab_in_cells(modifiers.shift, window, cx) {
                return true;
            }
            return self.find_text_key(keystroke, window, cx);
        }
        if self.assistant_focus.is_focused(window) && plain {
            // Letters that were meant for its box mustn't work the drawing.
            if keystroke.key == "escape" {
                self.focus.focus(window, cx);
            }
            return !matches!(keystroke.key.as_str(), "tab" | "enter" | "space");
        }
        let Some(chord) = chord(keystroke) else { return false };
        let is_for_wires = self.held.is_none() && self.wire_corners_key(&chord, cx);
        if is_for_wires || self.sheet_tools.is_busy() && self.tool_key(&chord, cx) {
            self.held = None;
            return true;
        }
        if self.draws_by_clicks() && self.held.is_none() && self.outline_key(&chord, cx) {
            return true;
        }
        let on_drawing = [&self.focus, &self.panes_focus[0], &self.panes_focus[1]]
            .iter()
            .any(|f| f.is_focused(window));
        let pane = (0..2)
            .find(|&i| self.panes_focus[i].is_focused(window))
            .unwrap_or(usize::from(!self.sheet_active()));
        // These work what has the keyboard, such as a button or a list.
        let is_for_focus = match chord.as_str() {
            "Space" | "Enter" => true,
            "Up" | "Down" => self.assembly.is_some(),
            _ => false,
        };
        let on_line = self.assembly.is_some() && self.tables_focus.is_focused(window);
        if self.held.is_none() && is_for_focus && !on_drawing && !on_line {
            return false;
        }
        if self.held.is_none() && (self.routing_key(&chord, cx) || self.wire_gap_key(&chord, cx)) {
            cx.notify();
            return true;
        }
        let held = self.held.take().map(|h| h.keys);
        match self.keys.press(held.as_deref(), &chord, |c| self.applies_here(c)) {
            Press::Run(id) => self.run(id, window, cx),
            Press::Wait(first) => {
                let timer = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(ms(6000)).await;
                    let _ = this.update(cx, |this, cx| {
                        this.held = None;
                        cx.notify();
                    });
                });
                self.held = Some(HeldKeys {
                    keys: first,
                    since: Instant::now(),
                    _timer: timer,
                });
            }
            Press::Cancel => {}
            Press::Nothing if chord == "Escape" && self.in_footprint() => self.footprint_escape(cx),
            Press::Nothing if chord == "Escape" && self.in_symbol() => self.symbol_escape(cx),
            Press::Nothing if chord == "Escape" => {
                if self.tool != "select" {
                    self.put_tool_away(cx);
                } else if !self.go_outside(cx) {
                    self.select(Selection::Nothing, true, cx);
                }
            }
            Press::Nothing if chord == "Tab" && on_drawing && self.select_beneath(cx) => {}
            Press::Nothing if chord == "Enter" && self.go_inside(cx) => {}
            Press::Nothing if chord == "Enter" && self.type_in_selected_cell(window, cx) => {}
            Press::Nothing if chord == "Shift+F10" || chord == "Contextmenu" => {
                let at = self.sliding.drawn.panes[usize::from(!self.sheet_active())];
                self.canvas_menu(at.x + at.w / 2., at.y + at.h / 2., window, cx);
            }
            Press::Nothing if on_drawing && self.drawing_key(self.drawing_in_pane(pane), &chord, cx) => {}
            Press::Nothing => return false,
        }
        cx.notify();
        true
    }

    /// The shortcuts of the bar that finds texts, which work while someone types in it. From any other box only the one
    /// that opens it does.
    fn find_text_key(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let held = keystroke.modifiers;
        if keystroke.key == "tab" && !held.modified() && self.tab_in_find_text(window, cx) {
            return true;
        }
        let is_letter = keystroke.key.chars().count() == 1 && !(held.control || held.platform || held.alt);
        let Some(chord) = chord(keystroke).filter(|_| !is_letter) else {
            return false;
        };
        let Press::Run(id) = self.keys.press(None, &chord, |c| self.applies_here(c)) else {
            return false;
        };
        let is_ours = id == "findsch" || self.types_in_find_text(window, cx);
        is_ours && self.run_find_text(id, window, cx)
    }

    /// A command from one of the system's own shortcuts or menus. While someone types, one that
    /// edits is about the text in the box, and never about the design behind it.
    pub(crate) fn run_or_edit_text(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        match edits_text(id).filter(|_| typing(&window.context_stack())) {
            Some(action) => window.dispatch_action(action, cx),
            None => self.run(id, window, cx),
        }
    }

    pub(crate) fn change_shortcut(&mut self, id: &'static str, keys: &str, cx: &mut Context<Self>) {
        let note = match self.keys.set(id, keys) {
            Changed::Set => "Shortcut changed.".to_owned(),
            Changed::Cleared => "Shortcut cleared.".to_owned(),
            Changed::Blocked => format!(
                "{} is already a shortcut on its own, so {} won't work.",
                show(keys.split(' ').next().unwrap_or_default()),
                show(keys)
            ),
            Changed::Lost(l) => {
                let more = l.len().saturating_sub(2);
                let names = l.iter().take(2).copied().collect::<Vec<_>>().join(" and ");
                let more = if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                };
                let keys = if l.len() > 1 { "their keys" } else { "its key" };
                format!("Shortcut set. Removed {keys} from {names}{more}.")
            }
        };
        self.keys_changed(cx);
        self.flash(note, cx);
    }

    pub(crate) fn keys_changed(&mut self, cx: &mut Context<Self>) {
        self.settings.keys = self.keys.own().clone();
        self.bind_keys(cx);
        self.save_settings_soon(cx);
        cx.notify();
    }

    pub(crate) fn bind_keys(&mut self, cx: &mut Context<Self>) {
        cx.clear_key_bindings();
        cx.bind_keys(self.base_keys.iter().cloned());
        // The keys of a text box win over these, as the box lies deeper in the window.
        let window = Rc::new(KeyBindingContextPredicate::Identifier("Workspace".into()));
        let ours = self.keys.native().into_iter().filter_map(|(id, stroke)| {
            // A key this system does not know is only missing from the menus.
            KeyBinding::load(&stroke, Box::new(Run { id }), Some(window.clone()), false, None, cx).ok()
        });
        let ours: Vec<_> = ours.collect();
        cx.bind_keys(ours);
        self.menu_stamp = Default::default();
    }
}

/// Whether a text box has the keys.
pub(crate) fn typing(contexts: &[KeyContext]) -> bool {
    contexts.iter().any(|c| c.contains("Input"))
}

/// What a text box calls the command, if it has one of its own.
fn edits_text(id: &str) -> Option<Box<dyn Action>> {
    Some(match id {
        "all" => Box::new(input::SelectAll),
        "cut" => Box::new(input::Cut),
        "copy" => Box::new(input::Copy),
        "paste" => Box::new(input::Paste),
        "undo" => Box::new(input::Undo),
        "redo" => Box::new(input::Redo),
        _ => return None,
    })
}
