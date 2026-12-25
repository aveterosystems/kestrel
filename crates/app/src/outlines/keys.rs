//! The keys of the tools that draw outlines. Most mean something only while an outline is begun.

use gpui::Context;

use super::choices::NEXT;
use crate::workspace::Workspace;

impl Workspace {
    /// A key while a tool that draws outlines is in hand. True when it meant something.
    pub(crate) fn outline_key(&mut self, chord: &str, cx: &mut Context<Self>) -> bool {
        if chord == NEXT {
            let name = self.settings.outlines.step(self.tool);
            let choices = self.settings.outlines;
            self.choose_outline(cx, |now| *now = choices);
            self.flash(format!("{name}."), cx);
            return true;
        }
        if !self.outlines.is_busy() {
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
        let can_close = self.outlines.drawing.as_ref().is_some_and(|d| d.closed().is_ok());
        if can_close {
            self.close_outline(cx);
        } else {
            self.end_outline(cx);
        }
        true
    }

    /// Takes back the last corner, and with no corner left what was begun.
    pub(crate) fn take_back_corner(&mut self, cx: &mut Context<Self>) -> bool {
        let has_corners = self.outlines.drawing.as_mut().is_some_and(|d| d.take_back());
        if has_corners {
            cx.notify();
        } else {
            self.end_outline(cx);
        }
        true
    }
}
