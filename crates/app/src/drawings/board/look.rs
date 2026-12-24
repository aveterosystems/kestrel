//! What is drawn of the board, in which colours, and what is lit.

use std::sync::Arc;

use ecad_model::{LayerId, LayerKind, Point, Side, mm};
use ecad_render::{Grid, Item, LayerMode, Mark, Strengths, Theme};
use gpui::{AnyElement, App, Context, IntoElement, px};

use crate::{
    drawings::{DrawingId, Thing, board::BoardLook, card::colour, shows::OtherLayers},
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// The board, filling its pane, with everything the pointer does on it. In 3D it lies over the flat drawing.
    pub fn board_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let solid = self.board_3d_view(1, cx);
        let on = self.drawing_in_pane(1);
        if let Some((view, true)) = solid {
            return self.drawing_view(on, vec![view], None, cx);
        }
        let look = self.board_look(cx);
        let radius = px(self.corner_radius());
        self.board_canvas.update(cx, |b, cx| {
            b.set_radius(radius);
            if b.drawer().look != look {
                b.change(cx).look_at(look);
            }
        });
        let mut failed = self.on_card.borrow().failed().map(str::to_owned);
        if on == DrawingId::Solid {
            failed = failed.or(self.board_3d.canvas.read(cx).drawer().failed().map(str::to_owned));
        }
        let mut list = vec![self.board_canvas.clone().into_any_element()];
        list.extend(solid.map(|s| s.0));
        self.drawing_view(on, list, failed, cx)
    }

    fn board_look(&self, cx: &App) -> BoardLook {
        let (s, d) = (&self.board_shows, &self.design);
        let near = if s.flipped { Side::Bottom } else { Side::Top };
        let on = |id| s.extras.contains(id);
        let layers = d.board.layers.iter().take(128).enumerate();
        let visible = layers.filter_map(|(i, l)| {
            let id = LayerId(i as u8);
            let show = match l.kind {
                LayerKind::Copper(_) => d.copper_at(id).and_then(|k| s.seen.get(k).copied()).unwrap_or(true),
                LayerKind::Edge => true,
                LayerKind::Silk => l.side == near && on("silk"),
                LayerKind::Courtyard => l.side == near && on("courtyard"),
                LayerKind::Fab => l.side == near && on("fab"),
                LayerKind::Mask => l.side == near && on("mask"),
                LayerKind::Paste => l.side == near && on("paste"),
                LayerKind::Adhesive | LayerKind::Margin | LayerKind::User => false,
            };
            show.then_some(id)
        });
        let [tracks, pads, vias, areas, dim] = s.strength;
        let usual = Strengths::default();
        let mut marks = vec![];
        if let Some((a, b, _)) = self.measured_span().filter(|_| self.tool == "measure") {
            marks.push(Mark::Measure(a, b));
        }
        if let Some((area, touching)) = self.drag_box(DrawingId::Board, cx) {
            marks.push(Mark::Box { area, touching });
        }
        BoardLook {
            visible: visible.collect(),
            active: d.facts.copper.get(s.layer).copied().unwrap_or(LayerId(0)),
            mode: match s.others {
                OtherLayers::Show => LayerMode::All,
                OtherLayers::Dim => LayerMode::Dim(dim),
                OtherLayers::Hide => LayerMode::Only,
            },
            strengths: Strengths {
                tracks,
                pads,
                vias,
                areas: areas * usual.areas,
                outlines: usual.outlines,
            },
            theme: Arc::new(self.board_theme()),
            grid: Some(Grid {
                step: mm(f64::from(s.grid)),
                origin: Point::ZERO,
                lines: false,
            }),
            names: on("names"),
            part_names: on("refs"),
            flipped: s.flipped,
            selected: self.selected_items(),
            hovered: match self.pointer.over {
                Some(Thing::Board(i)) => Some(i),
                _ => None,
            },
            marks,
            still: cx.reduce_motion(),
        }
    }

    pub fn board_theme(&self) -> Theme {
        let (t, b) = (&self.theme, &self.design.board);
        let mut to = if t.dark { Theme::dark(b) } else { Theme::light(b) };
        to.ground = colour(t.ground);
        to.board = colour(if t.dark { t.field } else { t.float });
        to.grid = colour(t.frame);
        to.ink = colour(t.ink);
        to.faint = colour(t.ink3);
        to.gold = colour(t.gold);
        to.error = colour(t.err);
        to.action = colour(t.act);
        for (i, l) in self.design.facts.copper.iter().enumerate() {
            if let Some(c) = to.layers.get_mut(l.0 as usize) {
                *c = colour(self.layer_colour(i));
            }
        }
        to
    }

    pub fn selected_items(&self) -> Arc<Vec<Item>> {
        Arc::new(match &self.selection {
            Selection::Nothing | Selection::Net(_) | Selection::Drawn(_) => vec![],
            Selection::Tracks(l) => l.iter().map(|&i| Item::Track(i as u32)).collect(),
            Selection::Vias(l) => l.iter().map(|&i| Item::Via(i as u32)).collect(),
            Selection::Parts(l) => l.iter().map(|&i| Item::Footprint(i as u32)).collect(),
        })
    }
}
