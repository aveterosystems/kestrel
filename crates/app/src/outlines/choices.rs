//! How the corners of a new outline go, which is remembered between runs, and where that is chosen: on the row
//! beside the tools.

use ecad_edit::outline::Bend;
use gpui::{Context, Div, ParentElement, Styled, div};
use serde::{Deserialize, Serialize};

use crate::{
    overlays::{MenuLine, OverlayContent},
    routing::{after, name},
    widgets::{opens, tool_chooser},
    workspace::Workspace,
};

/// How outlines are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct OutlineChoices {
    /// Of copper areas, rule areas and keep-outs.
    pub areas: AreaCorners,
    /// Of the board's outline.
    pub edge: EdgeShape,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AreaCorners {
    #[default]
    FortyFive,
    Ninety,
    Free,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum EdgeShape {
    /// Two opposite corners.
    #[default]
    Box,
    FortyFive,
    Ninety,
    Free,
    Arcs,
}

const AREA_CORNERS: [(AreaCorners, &str); 3] = [
    (AreaCorners::FortyFive, "45°"),
    (AreaCorners::Ninety, "90°"),
    (AreaCorners::Free, "Any angle"),
];

const EDGE_SHAPES: [(EdgeShape, &str); 5] = [
    (EdgeShape::Box, "Rectangle"),
    (EdgeShape::FortyFive, "Lines at 45°"),
    (EdgeShape::Ninety, "Lines at 90°"),
    (EdgeShape::Free, "Lines at any angle"),
    (EdgeShape::Arcs, "Lines and arcs"),
];

/// The key that steps to the next choice, as it does for tracks.
pub(super) const NEXT: &str = "Shift+Space";

impl OutlineChoices {
    /// How the next corner goes, or `None` for a box.
    pub(super) fn bend(&self, tool: &str) -> Option<Bend> {
        if tool != "outline" {
            return Some(match self.areas {
                AreaCorners::FortyFive => Bend::FortyFive,
                AreaCorners::Ninety => Bend::Ninety,
                AreaCorners::Free => Bend::Free,
            });
        }
        match self.edge {
            EdgeShape::Box => None,
            EdgeShape::FortyFive => Some(Bend::FortyFive),
            EdgeShape::Ninety => Some(Bend::Ninety),
            EdgeShape::Free => Some(Bend::Free),
            EdgeShape::Arcs => Some(Bend::Arc),
        }
    }

    /// Steps to the next choice for the tool, and says what it is called.
    pub(super) fn step(&mut self, tool: &str) -> &'static str {
        if tool == "outline" {
            let (next, name) = after(EDGE_SHAPES, self.edge);
            self.edge = next;
            name
        } else {
            let (next, name) = after(AREA_CORNERS, self.areas);
            self.areas = next;
            name
        }
    }
}

impl Workspace {
    /// The choice on the toolbar's row while a tool that draws outlines is in hand.
    pub(crate) fn outline_choices_in_short(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.draws_outline() {
            return None;
        }
        let choices = self.settings.outlines;
        let (title, now) = if self.tool == "outline" {
            ("Shape", name(&EDGE_SHAPES, choices.edge))
        } else {
            ("Corners", name(&AREA_CORNERS, choices.areas))
        };
        let button = tool_chooser("choose-outline", title, now, NEXT.into(), &self.theme);
        let button = opens(button, cx, |this, at, window, cx| {
            let list = this.outline_lines().into_iter().map(Some).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        Some(div().flex().flex_none().child(button))
    }

    /// The list to choose from, with what is chosen ticked.
    fn outline_lines(&self) -> Vec<MenuLine> {
        let now = self.settings.outlines;
        if self.tool == "outline" {
            let line = |(one, name): (EdgeShape, &'static str)| {
                MenuLine::new(name, move |this: &mut Workspace, _, cx| {
                    this.choose_outline(cx, |choices| choices.edge = one)
                })
                .on(one == now.edge)
            };
            return EDGE_SHAPES.map(line).into();
        }
        let line = |(one, name): (AreaCorners, &'static str)| {
            MenuLine::new(name, move |this: &mut Workspace, _, cx| {
                this.choose_outline(cx, |choices| choices.areas = one)
            })
            .on(one == now.areas)
        };
        AREA_CORNERS.map(line).into()
    }

    /// Changes how outlines are drawn, from the next corner on.
    pub(super) fn choose_outline(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut OutlineChoices)) {
        change(&mut self.settings.outlines);
        self.save_settings_soon(cx);
        let bend = self.settings.outlines.bend(self.tool);
        match (&mut self.outlines.drawing, bend) {
            (Some(drawing), Some(bend)) => drawing.bend = bend,
            // A box is begun by its first corner alone.
            (Some(drawing), None) => {
                self.outlines.corner = Some(drawing.start());
                self.outlines.drawing = None;
            }
            _ => {}
        }
        cx.notify();
    }
}
