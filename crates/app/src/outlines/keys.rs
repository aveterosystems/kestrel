//! The keys of the tools that draw outlines. Most mean something only while an outline is begun.

use gpui::Context;

use super::choices::NEXT;
use crate::workspace::{Selection, Workspace};

impl Workspace {
    /// A key while a tool that draws outlines is in hand. True when it meant something.
    pub(crate) fn outline_key(&mut self, chord: &str, cx: &mut Context<Self>) -> bool {
        if chord == NEXT && self.outline_keys().any(|(keys, _)| keys == NEXT) {
            let name = self.settings.outlines.step(self.tool);
            let choices = self.settings.outlines;
            self.choose_outline(cx, |now| *now = choices);
            self.flash(format!("{name}."), cx);
            return true;
        }
        if !self.outlines.is_busy() {
            // What was just made stays selected, so the first Esc brings back the tool's own settings.
            if chord == "Escape" && self.selection != Selection::Nothing {
                self.select(Selection::Nothing, true, cx);
                return true;
            }
            return false;
        }
        match chord {
            "Escape" => self.end_outline(cx),
            "Enter" => {
                self.close_outline(cx);
                true
            }
            "Space" => {
                if let Some(drawing) = &mut self.outlines.drawing {
                    drawing.turned = !drawing.turned;
                }
                cx.notify();
                true
            }
            "Backspace" | "Delete" => self.take_back_corner(cx),
            _ => false,
        }
    }

    /// A right click closes what was begun if it can be closed, and gives it up if not. False when nothing was.
    pub(crate) fn right_click_outline(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.outlines.is_busy() {
            return false;
        }
        let lines = self.tool == "shape" && self.draws_lines();
        let can_close = self.outlines.drawing.as_ref().is_some_and(|d| {
            if lines {
                !d.legs().is_empty()
            } else {
                d.closed().is_ok()
            }
        });
        if can_close {
            self.close_outline(cx);
        } else {
            self.end_outline(cx);
        }
        true
    }

    /// Takes back the last corner, and with no corner left what was begun.
    pub(crate) fn take_back_corner(&mut self, cx: &mut Context<Self>) -> bool {
        let has_corners = match &mut self.outlines.drawing {
            Some(drawing) => drawing.take_back(),
            None => self.outlines.points.pop().is_some() && !self.outlines.points.is_empty(),
        };
        if has_corners {
            cx.notify();
        } else {
            self.end_outline(cx);
        }
        true
    }
}
