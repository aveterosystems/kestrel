//! Corners by clicks, closing the outline, and the one step that puts it on the board. What is made from a fixed
//! number of clicks is made in `placed`.

use ecad_edit::outline::{Drawing, Leg, leg_shape};
use ecad_edit::{Command, New, schematic::row};
use ecad_model::{Keepout, LayerSet, NetId, Point, ShapeKind};
use gpui::{Context, Window};

use crate::{
    drawings::schematic::GRID,
    editing::places::snapped,
    sheet_shapes::SHEET_SHAPE,
    workspace::{Selection, Workspace},
};

/// How near the start a click closes the outline, in pixels.
const CLOSE_BY: f64 = 8.;

impl Workspace {
    /// The left button went down with a tool in hand. `twice` says that it is the second time in the same place, which
    /// closes the outline.
    pub(crate) fn outline_pressed(&mut self, at: Point, twice: bool, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.outline_landing(at, cx);
        let Some(bend) = self.settings.outlines.bend(self.tool) else {
            return self.point_pressed(at, window, cx);
        };
        let Some(drawing) = &mut self.outlines.drawing else {
            // The second click of a double-click belongs to the outline that the first one closed.
            if !twice {
                self.select(Selection::Nothing, false, cx);
                self.outlines.drawing = Some(Drawing::new(at, bend));
            }
            return cx.notify();
        };
        if drawing.closes_at(at) || twice {
            drawing.add(at);
            return self.close_outline(cx);
        }
        drawing.add(at);
        cx.notify();
    }

    /// Where a click lands: on the grid, or on the start when it is near enough to close the outline.
    pub(super) fn outline_landing(&self, at: Point, cx: &gpui::App) -> Point {
        if self.tool == "dim" {
            return self.dimension_landing(at, cx);
        }
        if self.sets_origin() {
            return self.origin_landing(at, cx);
        }
        let is_on_sheet = self.draws_sheet_shape();
        let reach = match is_on_sheet {
            true => self.on_sheet(CLOSE_BY, cx),
            false => self.pixels_on_board(CLOSE_BY, cx),
        };
        let start = self.outlines.drawing.as_ref().map(Drawing::start);
        if let Some(start) = start.filter(|s| s.distance(at) <= reach) {
            return start;
        }
        if is_on_sheet {
            snapped(at, GRID)
        } else {
            self.on_grid(at)
        }
    }

    /// Closes the outline and puts it on the board, or says why it cannot be.
    pub(super) fn close_outline(&mut self, cx: &mut Context<Self>) {
        let Some(drawing) = self.outlines.drawing.clone() else {
            return;
        };
        let made = match self.tool {
            "outline" => drawing.closed().map(|legs| self.edge_of(&legs)),
            "shape" => self
                .settings
                .outlines
                .shape
                .shapes_of(&drawing)
                .map(|kinds| self.drawings_of(kinds)),
            SHEET_SHAPE => return self.close_on_sheet(&drawing, cx),
            _ => drawing.ring().map(|ring| self.area_of(ring)),
        };
        match made {
            Ok(Some(new)) => {
                self.outlines.drawing = None;
                self.put_outline(new, cx);
            }
            Ok(None) => self.flash("This board has no Edge.Cuts layer.", cx),
            Err(why) => self.flash(why, cx),
        }
    }

    /// The same for lines or a polygon on a sheet, where the lines are one drawing.
    fn close_on_sheet(&mut self, drawing: &Drawing, cx: &mut Context<Self>) {
        let corners = match self.draws_lines() {
            true if drawing.legs().is_empty() => Err("A line needs two points."),
            true => Ok(std::iter::once(drawing.start())
                .chain(drawing.legs().iter().map(Leg::end))
                .collect()),
            false => drawing.ring().map(|mut ring| {
                ring.push(ring[0]);
                ring
            }),
        };
        match corners {
            Ok(corners) => {
                self.outlines.drawing = None;
                self.put_on_sheet(row(corners), cx);
            }
            Err(why) => self.flash(why, cx),
        }
    }

    /// The board's outline as a box between two corners.
    pub(super) fn edge_box(&mut self, a: Point, b: Point, cx: &mut Context<Self>) {
        if a.x == b.x || a.y == b.y {
            // The first corner stays, so the next click can do better.
            self.outlines.points = vec![a];
            return self.flash("The rectangle needs a width and a height.", cx);
        }
        let rect = ShapeKind::Rect { a, b, radius: 0 };
        let Ok(new) = New::outline(&self.design.board, rect) else {
            return self.flash("This board has no Edge.Cuts layer.", cx);
        };
        self.outlines.points.clear();
        self.put_outline(vec![new], cx);
    }

    /// Lines and arcs on the edge of the board.
    fn edge_of(&self, legs: &[Leg]) -> Option<Vec<New>> {
        legs.iter()
            .map(|leg| New::outline(&self.design.board, leg_shape(leg)).ok())
            .collect()
    }

    /// A copper area of the net chosen for it, or a rule area, on the layer being worked on. A keep-out is on every
    /// copper layer and forbids everything, as in Altium.
    fn area_of(&self, ring: Vec<Point>) -> Option<Vec<New>> {
        let layer = self.active_copper()?;
        let (layers, forbids) = match self.tool {
            "keepout" => {
                let all = Keepout {
                    tracks: true,
                    vias: true,
                    pads: true,
                    copper: true,
                    footprints: true,
                };
                (self.design.board.copper().collect(), Some(all))
            }
            "rulearea" => {
                // What KiCad forbids in a new rule area, from `pcbnew/zone_settings.cpp`.
                let usual = Keepout {
                    tracks: true,
                    vias: true,
                    pads: true,
                    copper: true,
                    footprints: false,
                };
                (std::iter::once(layer).collect::<LayerSet>(), Some(usual))
            }
            _ => (std::iter::once(layer).collect(), None),
        };
        Some(vec![New::area(layers, self.area_net(), ring, forbids)])
    }

    /// The net chosen for the next copper area, if the board still has it.
    pub(super) fn area_net(&self) -> NetId {
        let net = self.outlines.net;
        if (net.0 as usize) < self.design.board.nets.len() {
            net
        } else {
            NetId::NONE
        }
    }

    /// Puts what was drawn on the board as one step, selects it, and says what it is.
    pub(super) fn put_outline(&mut self, new: Vec<New>, cx: &mut Context<Self>) {
        let Some(change) = self.edit(&Command::Add(new), cx) else {
            return;
        };
        self.select(Selection::of(change.added.iter().copied()), false, cx);
        if let Some(layer) = self.drawing_layer().filter(|_| self.tool == "shape") {
            self.show_drawings_on(layer, cx);
        }
        let layer = self
            .active_copper()
            .map_or("", |l| self.design.layer_name(l))
            .to_owned();
        let said = match self.tool {
            "zone" => match self.area_net() {
                NetId::NONE => format!("Copper area added on {layer}. Choose its net in Properties."),
                net => format!("Copper area added on {layer} for {}.", self.design.net_name(net)),
            },
            "rulearea" => format!("Rule area on {layer}."),
            "keepout" => "Keep-out added on all copper layers.".into(),
            "shape" => format!(
                "Drawn on {}.",
                self.drawing_layer().map_or("", |l| self.design.layer_name(l))
            ),
            _ => "Board outline drawn.".into(),
        };
        self.flash(said, cx);
    }
}
