//! What is drawn over the sheet while a tool is in hand: the wire so far, and where a click would land.

use ecad_model::{Nm, Point, Rect};
use ecad_render::{Mark, Tone};

use gpui::App;

use crate::{
    drawings::schematic::GRID,
    editing::places::snapped,
    sheet_shapes::TEXT_BOX,
    sheet_tools::{Line, naming::Naming},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn tool_marks(&self, cx: &App) -> Vec<Mark> {
        if !self.draws_on_sheet() {
            return vec![];
        }
        let tools = &self.sheet_tools;
        if let Some(name_box) = &tools.naming {
            return match name_box.what {
                Naming::Sheet(area) | Naming::Text(Some(area)) => vec![boxed(area)],
                Naming::Words(_) | Naming::Block(_) => vec![],
                _ => vec![Mark::Dot(name_box.at, Tone::Gold)],
            };
        }
        let Some(at) = self.pointer_on_sheet() else {
            return tools.line.as_ref().map_or(vec![], |line| legs(line, line.last()));
        };
        match self.tool {
            "sheet" => match (tools.corner, self.edge_near(at)) {
                (Some(corner), _) => vec![boxed(Rect::around([corner, snapped(at, GRID)]))],
                (None, Some((_, place))) => vec![self.ring(place, cx)],
                (None, None) => vec![Mark::Dot(snapped(at, GRID), Tone::Gold)],
            },
            TEXT_BOX => match tools.corner {
                Some(corner) => vec![boxed(Rect::around([corner, snapped(at, GRID)]))],
                None => vec![Mark::Dot(snapped(at, GRID), Tone::Gold)],
            },
            "breakwire" => self.wire_gap_at(at, cx).map_or(vec![], |gap| {
                // The dots show how far it goes on a wire that is red itself.
                let ends = [gap.from, gap.to].map(|end| Mark::Dot(end, Tone::Error));
                [&[Mark::Line(gap.from, gap.to, Tone::Error)], &ends[..]].concat()
            }),
            "note" => vec![Mark::Dot(snapped(at, GRID), Tone::Gold)],
            _ => {
                let landing = self.click_lands(at, cx);
                let mut marks = tools.line.as_ref().map_or(vec![], |line| legs(line, landing.at));
                marks.push(match landing.joins {
                    Some(_) => self.ring(landing.at, cx),
                    None => Mark::Dot(landing.at, Tone::Gold),
                });
                marks
            }
        }
    }

    /// The ring that says that a click joins what is in it. It is as large on screen whatever the zoom.
    fn ring(&self, at: Point, cx: &App) -> Mark {
        const RADIUS: f64 = 7.;
        Mark::Ring(at, self.on_sheet(RADIUS, cx) as Nm, Tone::Gold)
    }

    /// How long something is on the sheet that is so long on screen, in points.
    pub(crate) fn on_sheet(&self, points: f64, cx: &App) -> f64 {
        let eye = &self.sheet_canvas.read(cx).drawer().eye;
        (eye.place([points, 0.]) - eye.place([0., 0.])).x.abs() as f64
    }
}

fn boxed(area: Rect) -> Mark {
    Mark::Box { area, touching: false }
}

/// The pieces of a line that goes on to a place.
fn legs(line: &Line, to: Point) -> Vec<Mark> {
    let path = line.to(to);
    path.windows(2)
        .map(|leg| Mark::Line(leg[0], leg[1], Tone::Gold))
        .collect()
}
