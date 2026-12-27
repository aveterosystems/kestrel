//! Placing test points: on the net of what is clicked, on the side of the layer that is worked on.

use std::sync::Arc;

use ecad_edit::{Item, TestPoint};
use ecad_model::{MM, NetId, Nm, Point, Side};
use ecad_render::Laying;
use ecad_route::{NoTestPoint, PlacedTestPoint, TestPointOptions, World, place_test_point};
use gpui::{AnyElement, App, Context, Div, FontWeight, IntoElement, ParentElement, Styled, Window, div};
use serde::{Deserialize, Serialize};

use super::{picture::picture, ready::Wish};
use crate::{
    editing::{boxes::Figure, places::snapped},
    overlays::MenuLine,
    workspace::Workspace,
};

/// The pads of KiCad's library.
const SIZES: [Nm; 6] = [MM, 3 * MM / 2, 2 * MM, 5 * MM / 2, 3 * MM, 4 * MM];

/// The test point that is placed next.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct TestPointChoice {
    pub size: Nm,
    /// `None` for a pad on one side.
    pub hole: Option<Nm>,
}

impl Default for TestPointChoice {
    fn default() -> Self {
        Self {
            size: SIZES[0],
            hole: None,
        }
    }
}

impl TestPointChoice {
    fn point(self) -> TestPoint {
        TestPoint {
            size: self.size,
            hole: self.hole,
        }
    }

    /// The same with or without a hole, which is half as wide as the pad, as in most of KiCad's library.
    fn with_hole(self, has_hole: bool) -> Self {
        Self {
            hole: has_hole.then_some(self.size / 2),
            ..self
        }
    }

    /// The same with another pad. The hole stays, unless it no longer fits.
    fn wide(self, size: Nm) -> Self {
        let hole = self.hole.map(|hole| if hole < size { hole } else { size / 2 });
        Self { size, hole }
    }

    pub(super) fn type_name(self) -> &'static str {
        if self.hole.is_some() { "Through hole" } else { "Pad" }
    }
}

impl Workspace {
    /// Shows where the next click would put a test point.
    pub(super) fn aim_test_point(&mut self, at: Point, cx: &App) {
        let now = self.editing.revision;
        // After an edit it follows as soon as the board is ready again.
        if self.tool == "testpoint"
            && let Some((_, world)) = self.routing.world.as_ref().filter(|ready| ready.0 == now)
        {
            self.routing.test_point = Some(self.test_point_at(at, world, cx));
        }
    }

    pub(super) fn click_test_point(&mut self, at: Point, cx: &mut Context<Self>) {
        let Some(world) = self.ready_world(cx) else {
            self.routing.wish = Some(Wish::TestPoint(at));
            return;
        };
        let placed = match self.test_point_at(at, &world, cx) {
            Ok(placed) => placed,
            Err(why) => return self.flash(why.to_string(), cx),
        };
        match placed.command(&self.design.board) {
            Ok(command) => {
                // It is selected then, so the next one takes its net where there is none.
                self.lay(&command, picture(&[&placed.laid()], 0, &[]), cx);
            }
            Err(why) => self.flash(why.to_string(), cx),
        }
    }

    /// On what is under the pointer, or else on the grid, with the net that is selected if there is none.
    fn test_point_at(&self, at: Point, world: &Arc<World>, cx: &App) -> Result<PlacedTestPoint, NoTestPoint> {
        let (reach, grid) = self.aim(cx);
        let mut options = TestPointOptions {
            point: self.settings.routing.test_point.point(),
            net: None,
            side: self.side_worked_on(),
            mode: self.settings.routing.mode,
            reach,
        };
        let found = place_test_point(world, at, &options);
        if found != Err(NoTestPoint::NoNet) {
            return found;
        }
        options.net = self.selected_net().or_else(|| self.net_of_selected_test_point());
        place_test_point(world, snapped(at, grid), &options)
    }

    /// The bottom while its copper is worked on, and otherwise the top.
    fn side_worked_on(&self) -> Side {
        let layer = self.board_shows.layer;
        let is_last = layer > 0 && layer + 1 == self.design.facts.copper.len();
        if is_last { Side::Bottom } else { Side::Top }
    }

    /// The net of a part that is selected and has one pad only.
    fn net_of_selected_test_point(&self) -> Option<NetId> {
        let [Item::Footprint(n)] = self.selection.things()[..] else {
            return None;
        };
        match &self.design.board.footprints.get(n as usize)?.pads[..] {
            [pad] => Some(pad.net),
            _ => None,
        }
    }

    pub(super) fn test_point_picture(&self) -> Option<Laying> {
        let placed = self.routing.test_point.as_ref()?.as_ref().ok()?;
        Some(picture(&[&placed.laid()], 0, &placed.clashes))
    }

    /// The note at the pointer.
    pub(super) fn test_point_note(&self) -> Option<Vec<Div>> {
        let quiet = |words: String| div().text_color(self.theme.ink2).child(words);
        Some(match self.routing.test_point.as_ref()? {
            Ok(placed) => {
                let net = self.design.net_name(placed.net);
                let size = self.unit().full(placed.point.size as f64, 2);
                let place = match (placed.point.hole, placed.side) {
                    (Some(hole), _) => format!("with a hole of {}", self.unit().full(hole as f64, 2)),
                    (None, Side::Bottom) => "on the bottom".to_owned(),
                    (None, _) => "on the top".to_owned(),
                };
                let mut lines = vec![
                    div().font_weight(FontWeight::SEMIBOLD).child(net),
                    quiet(format!("Test point {size} {place}")),
                ];
                if placed.on.is_none() {
                    lines.push(quiet("Not on its net's copper. Route to it.".to_owned()));
                }
                lines.extend(self.clash_lines(&placed.clashes));
                lines
            }
            Err(why) => vec![quiet(why.to_string())],
        })
    }

    /// The net that the next one would join, or what the tool waits for.
    pub(super) fn about_test_point(&self) -> String {
        match &self.routing.test_point {
            Some(Ok(placed)) => self.design.net_name(placed.net).to_owned(),
            _ => "Click a track, via or copper area.".to_owned(),
        }
    }

    /// The size of the next one, and of its hole if it has one.
    pub(super) fn test_point_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let has_hole = self.settings.routing.test_point.hole.is_some();
        let figures = [Figure::TestPointSize, Figure::TestPointHole];
        let boxes = self.figure_boxes(&figures[..if has_hole { 2 } else { 1 }], window, cx);
        let size = self.unit().full(self.settings.routing.test_point.size as f64, 2);
        let sizes = self.choice_box("testpointsizes", "Sizes", size, cx, Self::test_point_sizes);
        let body = vec![boxes.into_any_element(), sizes.mt(gpui::px(6.)).into_any_element()];
        self.section("Size", self.unit().name(), body, window, cx)
    }

    fn test_point_sizes(&self) -> Vec<MenuLine> {
        let now = self.settings.routing.test_point;
        let line = |size: Nm| {
            MenuLine::new(self.unit().full(size as f64, 2), move |this: &mut Self, _, cx| {
                this.choose_test_point(now.wide(size), cx)
            })
            .on(size == now.size)
        };
        SIZES.map(line).into()
    }

    pub(super) fn test_point_types(&self) -> Vec<MenuLine> {
        let now = self.settings.routing.test_point;
        let line = |has_hole: bool| {
            let new = now.with_hole(has_hole);
            MenuLine::new(new.type_name(), move |this: &mut Self, _, cx| {
                // The one there is keeps its hole.
                if this.settings.routing.test_point.hole.is_some() != has_hole {
                    this.choose_test_point(new, cx);
                }
            })
            .on(now.hole.is_some() == has_hole)
        };
        vec![line(false), line(true)]
    }

    /// Takes a size that was typed, or says why there is no such test point. Nothing typed is the usual one.
    pub(super) fn type_test_point(
        &mut self,
        figure: Figure,
        value: Option<Nm>,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        let now = self.settings.routing.test_point;
        let new = match figure {
            Figure::TestPointHole => TestPointChoice {
                hole: value.or(Some(now.size / 2)),
                ..now
            },
            _ => TestPointChoice {
                size: value.unwrap_or(TestPointChoice::default().size),
                ..now
            },
        };
        if let Some(why) = new.point().fault() {
            return Err(why);
        }
        self.choose_test_point(new, cx);
        Ok(())
    }

    fn choose_test_point(&mut self, to: TestPointChoice, cx: &mut Context<Self>) {
        self.routing.test_point = None;
        self.choose_routing(cx, |choices| choices.test_point = to);
    }
}
