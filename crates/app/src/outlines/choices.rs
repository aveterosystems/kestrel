//! What the tools that draw on the board make, which is remembered between runs, and where that is chosen: on the row
//! beside the tools.

use ecad_edit::outline::{Bend, ShapeTool};
use ecad_edit::{HoleKind, MountingHole};
use ecad_model::{Nm, to_mm};
use gpui::{Context, Div, ParentElement, Styled, div, px};
use serde::{Deserialize, Serialize};

use crate::{
    dimensions::{DimensionChoices, KINDS},
    overlays::{MenuLine, OverlayContent},
    routing::{after, name},
    sheet_shapes::SHEET_SHAPE,
    widgets::{opens, tool_chooser},
    workspace::Workspace,
};

/// How outlines, drawings and holes are made.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct OutlineChoices {
    /// Of copper areas, rule areas, keep-outs, and lines and outlines that are drawn.
    pub areas: AreaCorners,
    /// Of the board's outline.
    pub edge: EdgeShape,
    /// What the drawing tool makes.
    #[serde(with = "SavedShape")]
    pub shape: ShapeTool,
    /// What the drawing tool of a sheet makes.
    #[serde(with = "SavedShape")]
    pub sheet_shape: ShapeTool,
    /// Whether new circles, boxes and outlines on the board are filled.
    pub filled: bool,
    /// Of a new mounting hole.
    pub hole_drill: Nm,
    #[serde(with = "SavedHoleKind")]
    pub hole_kind: HoleKind,
    pub dimension: DimensionChoices,
}

impl Default for OutlineChoices {
    fn default() -> Self {
        Self {
            areas: AreaCorners::default(),
            edge: EdgeShape::default(),
            shape: ShapeTool::default(),
            sheet_shape: ShapeTool::default(),
            filled: false,
            // For M3, the most common screw.
            hole_drill: MountingHole::COMMON[2].1,
            hole_kind: HoleKind::default(),
            dimension: DimensionChoices::default(),
        }
    }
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

#[derive(Serialize, Deserialize)]
#[serde(remote = "ShapeTool", rename_all = "lowercase")]
enum SavedShape {
    Line,
    Arc,
    Circle,
    Rectangle,
    Polygon,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "HoleKind", rename_all = "lowercase")]
enum SavedHoleKind {
    Unplated,
    Plated,
    PlatedWithRing,
}

pub(crate) const AREA_CORNERS: [(AreaCorners, &str); 3] = [
    (AreaCorners::FortyFive, "45°"),
    (AreaCorners::Ninety, "90°"),
    (AreaCorners::Free, "Any angle"),
];

pub(crate) const EDGE_SHAPES: [(EdgeShape, &str); 5] = [
    (EdgeShape::Box, "Rectangle"),
    (EdgeShape::FortyFive, "Lines at 45°"),
    (EdgeShape::Ninety, "Lines at 90°"),
    (EdgeShape::Free, "Lines at any angle"),
    (EdgeShape::Arcs, "Lines and arcs"),
];

const SHAPES: [(ShapeTool, &str); 5] = [
    (ShapeTool::Line, "Lines"),
    (ShapeTool::Arc, "Arc"),
    (ShapeTool::Circle, "Circle"),
    (ShapeTool::Rectangle, "Rectangle"),
    (ShapeTool::Polygon, "Polygon"),
];

pub(crate) const HOLE_KINDS: [(HoleKind, &str); 3] = [
    (HoleKind::Unplated, "Not plated"),
    (HoleKind::Plated, "Plated"),
    (HoleKind::PlatedWithRing, "Annular ring"),
];

/// The key that steps to the next choice, as it does for tracks.
pub(crate) const NEXT: &str = "Shift+Space";

/// One of the buttons on the row, each opening its list.
#[derive(Clone, Copy, PartialEq)]
enum Chooser {
    Corners,
    Edge,
    Shape,
    SheetShape,
    HoleSize,
    HoleKind,
    Dimension,
}

impl AreaCorners {
    pub(crate) fn bend(self) -> Bend {
        match self {
            Self::FortyFive => Bend::FortyFive,
            Self::Ninety => Bend::Ninety,
            Self::Free => Bend::Free,
        }
    }
}

impl OutlineChoices {
    /// What a drawing tool makes, on the board or on a sheet.
    pub(super) fn shape_of(&self, tool: &str) -> ShapeTool {
        if tool == SHEET_SHAPE {
            self.sheet_shape
        } else {
            self.shape
        }
    }

    /// Whether what the tool of a sheet makes goes round something that can be filled.
    pub(crate) fn makes_inside(&self) -> bool {
        !matches!(self.sheet_shape, ShapeTool::Line | ShapeTool::Arc)
    }

    /// How the next corner goes, or `None` for a tool that makes what it makes from a fixed number of clicks.
    pub(super) fn bend(&self, tool: &str) -> Option<Bend> {
        let areas = self.areas.bend();
        match tool {
            "outline" => match self.edge {
                EdgeShape::Box => None,
                EdgeShape::FortyFive => Some(Bend::FortyFive),
                EdgeShape::Ninety => Some(Bend::Ninety),
                EdgeShape::Free => Some(Bend::Free),
                EdgeShape::Arcs => Some(Bend::Arc),
            },
            "shape" | SHEET_SHAPE => self.shape_of(tool).clicks().is_none().then_some(areas),
            "text" | "hole" | "dim" | "partroom" | "gridorigin" | "drillorigin" => None,
            _ => Some(areas),
        }
    }

    /// How many clicks make one with a tool that does not draw corner by corner.
    pub(super) fn clicks(&self, tool: &str) -> usize {
        match tool {
            "shape" | SHEET_SHAPE => self.shape_of(tool).clicks().unwrap_or(2),
            "text" | "hole" | "gridorigin" | "drillorigin" => 1,
            "dim" => self.dimension.kind.clicks(),
            _ => 2,
        }
    }

    /// Steps to the next choice for the tool, and says what it is called.
    pub(super) fn step(&mut self, tool: &str) -> String {
        match tool {
            "outline" => step(&EDGE_SHAPES, &mut self.edge),
            "shape" => step(&SHAPES, &mut self.shape),
            SHEET_SHAPE => step(&SHAPES, &mut self.sheet_shape),
            "dim" => step(&KINDS, &mut self.dimension.kind),
            "hole" => {
                let at = MountingHole::COMMON.iter().position(|(_, d)| *d == self.hole_drill);
                let (name, drill) = MountingHole::COMMON[at.map_or(0, |at| (at + 1) % 4)];
                self.hole_drill = drill;
                name.to_owned()
            }
            _ => step(&AREA_CORNERS, &mut self.areas),
        }
    }

    /// What a hole of the chosen size is called: the screw it takes, or its width.
    pub(super) fn hole_size(&self) -> String {
        let common = MountingHole::COMMON.iter().find(|(_, d)| *d == self.hole_drill);
        common.map_or(format!("{} mm", to_mm(self.hole_drill)), |(name, _)| (*name).to_owned())
    }

    /// The hole that is made next.
    pub(super) fn hole(&self) -> MountingHole {
        MountingHole {
            drill: self.hole_drill,
            kind: self.hole_kind,
        }
    }

    fn choosers(&self, tool: &str) -> Vec<Chooser> {
        match tool {
            "outline" => vec![Chooser::Edge],
            "shape" if self.shape.clicks().is_none() => vec![Chooser::Shape, Chooser::Corners],
            "shape" => vec![Chooser::Shape],
            SHEET_SHAPE if self.sheet_shape.clicks().is_none() => vec![Chooser::SheetShape, Chooser::Corners],
            SHEET_SHAPE => vec![Chooser::SheetShape],
            "hole" => vec![Chooser::HoleSize, Chooser::HoleKind],
            "text" | "partroom" | "gridorigin" | "drillorigin" => vec![],
            "dim" => vec![Chooser::Dimension],
            _ => vec![Chooser::Corners],
        }
    }
}

impl Chooser {
    fn title(self) -> &'static str {
        match self {
            Self::Corners => "Corners",
            Self::Edge | Self::Shape | Self::SheetShape => "Shape",
            Self::HoleSize => "Size",
            Self::HoleKind | Self::Dimension => "Type",
        }
    }

    fn now(self, choices: &OutlineChoices) -> String {
        match self {
            Self::Corners => name(&AREA_CORNERS, choices.areas).into(),
            Self::Edge => name(&EDGE_SHAPES, choices.edge).into(),
            Self::Shape => name(&SHAPES, choices.shape).into(),
            Self::SheetShape => name(&SHAPES, choices.sheet_shape).into(),
            Self::HoleSize => choices.hole_size(),
            Self::HoleKind => name(&HOLE_KINDS, choices.hole_kind).into(),
            Self::Dimension => name(&KINDS, choices.dimension.kind).into(),
        }
    }

    /// The list to choose from, with what is chosen ticked.
    fn lines(self, now: &OutlineChoices) -> Vec<MenuLine> {
        fn lines<T: Copy + PartialEq + 'static>(
            all: &[(T, &'static str)],
            now: T,
            set: fn(&mut OutlineChoices, T),
        ) -> Vec<MenuLine> {
            let line = |&(one, name): &(T, &'static str)| {
                MenuLine::new(name, move |this: &mut Workspace, _, cx| {
                    this.choose_outline(cx, |choices| set(choices, one))
                })
                .on(one == now)
            };
            all.iter().map(line).collect()
        }
        match self {
            Self::Corners => lines(&AREA_CORNERS, now.areas, |c, v| c.areas = v),
            Self::Edge => lines(&EDGE_SHAPES, now.edge, |c, v| c.edge = v),
            Self::Shape => lines(&SHAPES, now.shape, |c, v| c.shape = v),
            Self::SheetShape => lines(&SHAPES, now.sheet_shape, |c, v| c.sheet_shape = v),
            Self::HoleSize => lines(&MountingHole::COMMON.map(|(n, d)| (d, n)), now.hole_drill, |c, v| {
                c.hole_drill = v
            }),
            Self::HoleKind => lines(&HOLE_KINDS, now.hole_kind, |c, v| c.hole_kind = v),
            Self::Dimension => lines(&KINDS, now.dimension.kind, |c, v| c.dimension.kind = v),
        }
    }
}

impl Workspace {
    /// The choices on the toolbar's row while a tool that draws by clicks is in hand.
    pub(crate) fn outline_choices_in_short(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.draws_by_clicks() {
            return None;
        }
        let choices = self.settings.outlines;
        let buttons = choices.choosers(self.tool).into_iter().enumerate().map(|(n, chooser)| {
            // The first one steps by its key.
            let keys = if n == 0 { NEXT.into() } else { String::new() };
            let id = ("choose-outline", n);
            let button = tool_chooser(id, chooser.title(), chooser.now(&choices), keys, &self.theme);
            opens(button, cx, move |this, at, window, cx| {
                let list = chooser.lines(&this.settings.outlines).into_iter().map(Some).collect();
                this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
            })
        });
        Some(div().flex().flex_none().gap(px(6.)).children(buttons))
    }

    /// Changes what the tools make, from the next corner on.
    pub(crate) fn choose_outline(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut OutlineChoices)) {
        change(&mut self.settings.outlines);
        self.save_settings_soon(cx);
        let bend = self.settings.outlines.bend(self.tool);
        match (&mut self.outlines.drawing, bend) {
            (Some(drawing), Some(bend)) => drawing.bend = bend,
            // What is made by clicks alone starts again from the first one.
            (Some(drawing), None) => {
                self.outlines.points = vec![drawing.start()];
                self.outlines.drawing = None;
            }
            (None, Some(_)) => self.outlines.points.clear(),
            (None, None) => {
                if self.outlines.points.len() >= self.settings.outlines.clicks(self.tool) {
                    self.outlines.points.clear();
                }
            }
        }
        cx.notify();
    }
}

/// Steps to the next of a list, and says what it is called.
fn step<T: Copy + PartialEq, const N: usize>(all: &[(T, &'static str); N], now: &mut T) -> String {
    let (next, name) = after(*all, *now);
    *now = next;
    name.to_owned()
}
