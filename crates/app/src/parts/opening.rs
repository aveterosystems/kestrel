//! The part browser as a window, or as a panel beside the drawings. The layout remembers which it is.

use gpui::{Context, Focusable, Keystroke, Window};

use crate::{
    layout::{Panel, Rect},
    overlays::OverlayContent,
    workspace::{View, Workspace},
};

impl Workspace {
    /// Whether the part browser is a panel now, and not a window.
    pub(crate) fn parts_docked(&self) -> bool {
        self.settings.layout.is_on(Panel::Library)
    }

    /// Whether the part browser is anywhere in sight.
    pub(super) fn parts_on_show(&self) -> bool {
        let in_window = matches!(
            self.overlay.as_ref().map(|overlay| &overlay.what),
            Some(OverlayContent::Parts)
        );
        in_window || self.parts_docked()
    }

    /// Opens the part browser, or goes to it where it stays beside the drawings.
    pub(crate) fn open_parts(&mut self, for_sheet: bool, window: &mut Window, cx: &mut Context<Self>) {
        if for_sheet && !(self.view == View::Split && !self.settings.layout.twin) {
            self.set_view(View::Schematic, cx);
        }
        self.parts.for_sheet = for_sheet;
        if self.parts_docked() {
            self.change_layout(cx, |layout| layout.show(Panel::Library, true));
        } else {
            self.open_overlay(OverlayContent::Parts, Rect::default(), window, cx);
        }
        self.need_libraries(cx);
        self.find_parts(cx);
        self.inputs.parts.clone().update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    /// Makes a panel of the window, or a window of the panel.
    pub(super) fn dock_parts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.parts.choosing = None;
        if self.parts_docked() {
            self.parts.for_sheet = self.sheet_active();
            self.change_layout(cx, |layout| layout.show(Panel::Library, false));
            self.open_overlay(OverlayContent::Parts, Rect::default(), window, cx);
        } else {
            self.close_overlay(window, cx);
            self.change_layout(cx, |layout| layout.show(Panel::Library, true));
        }
        self.focus_part_search(window, cx);
    }

    fn focus_part_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.inputs.parts.clone();
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// The keys of the part browser. True when the key was used.
    pub(crate) fn parts_key(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if keystroke.modifiers.modified() {
            return false;
        }
        let is_choosing = self.parts.choosing.is_some();
        match keystroke.key.as_str() {
            "escape" if is_choosing => {
                self.parts.choosing = None;
                self.focus_part_search(window, cx);
                cx.notify();
            }
            _ if is_choosing => return false,
            "escape" if self.parts.import.is_some() => self.leave_import(cx),
            "down" => self.step_part(1, cx),
            "up" => self.step_part(-1, cx),
            "pagedown" => self.step_part(10, cx),
            "pageup" => self.step_part(-10, cx),
            "enter" if self.types_in_parts(window, cx) => self.place_part(window, cx),
            _ => return false,
        }
        true
    }

    /// Whether the keyboard is in the search field of the parts, or on their list.
    pub(crate) fn types_in_parts(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.inputs.parts.read(cx).focus_handle(cx).is_focused(window) || self.parts.focus.is_focused(window)
    }
}
