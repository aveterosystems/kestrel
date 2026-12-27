//! How new wires and buses bend: at 90°, at 45° or at any angle. It is remembered between runs.

use ecad_edit::outline::Bend;
use gpui::{Context, Div, Stateful};

use crate::{
    outlines::{AREA_CORNERS, AreaCorners, NEXT},
    overlays::{MenuLine, OverlayContent},
    routing::{after, name},
    widgets::{opens, tool_chooser},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn wire_bend(&self) -> Bend {
        self.settings.wire_corners.bend()
    }

    /// The button on the toolbar's row while wires or buses are drawn.
    pub(crate) fn wire_corners_in_short(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if !self.draws_wires() {
            return None;
        }
        let now = name(&AREA_CORNERS, self.settings.wire_corners).to_owned();
        let button = tool_chooser("choose-wire-corners", "Corners", now, NEXT.into(), &self.theme);
        Some(opens(button, cx, |this, at, window, cx| {
            let line = |(one, name): (AreaCorners, &'static str)| {
                let line = MenuLine::new(name, move |this: &mut Workspace, _, cx| this.set_wire_corners(one, cx));
                Some(line.on(one == this.settings.wire_corners))
            };
            let list = AREA_CORNERS.map(line).into();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        }))
    }

    /// Steps to the next way to bend by its key. False if that isn't what the key is for now.
    pub(crate) fn wire_corners_key(&mut self, chord: &str, cx: &mut Context<Self>) -> bool {
        if chord != NEXT || !self.draws_wires() {
            return false;
        }
        let (next, name) = after(AREA_CORNERS, self.settings.wire_corners);
        self.set_wire_corners(next, cx);
        self.flash(format!("{name}."), cx);
        true
    }

    pub(crate) fn set_wire_corners(&mut self, corners: AreaCorners, cx: &mut Context<Self>) {
        self.settings.wire_corners = corners;
        self.save_settings_soon(cx);
        if let Some(line) = &mut self.sheet_tools.line {
            line.bend(corners.bend());
        }
        cx.notify();
    }

    fn draws_wires(&self) -> bool {
        matches!(self.tool, "wire" | "bus") && self.draws_on_sheet()
    }
}
