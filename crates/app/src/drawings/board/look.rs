//! What is drawn of the board, in which colours, and what is lit.

use std::sync::Arc;

use ecad_model::{Board, LayerId, LayerKind, NetId, Side};
use ecad_render::{Grid, Item, LayerMode, Mark, Strengths, Theme, UNDER_WAY};
use gpui::{AnyElement, App, Context, Hsla, IntoElement};

use crate::{
    drawings::{
        DrawingId, Thing,
        board::BoardLook,
        card::{colour, shown},
        shows::{OtherLayers, extra_of},
    },
    theme::hex,
    workspace::{Selection, View, Workspace, drawn},
};

impl Workspace {
    /// The board, filling its pane, with everything the pointer does on it. In 3D it lies over the flat drawing.
    pub(crate) fn board_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let solid = self.board_3d_view(1, cx);
        let on = self.drawing_in_pane(1);
        if let Some((view, true)) = solid {
            let mut list = vec![view];
            list.extend(self.result_marks(on, cx));
            return self.drawing_view(on, list, None, cx);
        }
        let look = self.board_look(cx);
        let corners = self.pane_corners(1);
        self.board_canvas.update(cx, |b, cx| {
            b.set_corners(corners);
            if b.drawer().look != look {
                b.change(cx).look_at(look);
            }
        });
        let mut failed = self.on_card.borrow().failed().map(str::to_owned);
        if on == DrawingId::Solid {
            failed = failed.or(self.board_3d.canvas.read(cx).drawer().failed().map(str::to_owned));
        }
        let mut list = vec![self.board_canvas.clone().into_any_element()];
        let is_flat = solid.is_none();
        list.extend(solid.map(|s| s.0));
        list.extend(self.result_marks(on, cx));
        list.extend(self.gap_note().filter(|_| is_flat));
        self.drawing_view(on, list, failed, cx)
    }

    /// The layers of the board that show.
    pub(crate) fn visible_layers(&self) -> impl Iterator<Item = LayerId> {
        let (shows, design) = (&self.board_shows, self.drawn_design());
        let near = if shows.flipped { Side::Bottom } else { Side::Top };
        let layers = design.board.layers.iter().take(128).enumerate();
        let visible = layers.filter_map(move |(i, l)| {
            let id = LayerId(i as u8);
            let show = match l.kind {
                LayerKind::Copper(_) => design
                    .copper_at(id)
                    .and_then(|k| shows.seen.get(k).copied())
                    .unwrap_or(true),
                LayerKind::Edge => true,
                kind => {
                    let is_near = l.side == near || kind == LayerKind::User;
                    is_near && extra_of(kind).is_some_and(|id| shows.extras.contains(id))
                }
            };
            show.then_some(id)
        });
        // What is looked at has to be seen.
        visible.chain(self.chosen_layer())
    }

    pub(super) fn board_look(&self, cx: &App) -> BoardLook {
        let shows = &self.board_shows;
        let design = self.drawn_design();
        let on = |id| shows.extras.contains(id);
        let [tracks, pads, vias, _, dim] = shows.strength;
        let grid = self.grid();
        let usual = Strengths::default();
        // Results are about the copper that is there.
        let shows_ratsnest = on("ratsnest") && self.view != View::Simulate;
        let mut marks = self.room_marks(&design.board);
        marks.extend(self.chosen_marks(DrawingId::Board));
        marks.extend(self.first_pad_marks());
        if let Some((a, b, _)) = self.measured_span().filter(|_| self.tool == "measure") {
            marks.push(Mark::Measure(a, b));
        }
        if let Some((area, touching)) = self.drag_box(DrawingId::Board, cx) {
            marks.push(Mark::Box { area, touching });
        }
        marks.extend(self.origin_marks());
        marks.extend(self.routing_marks());
        marks.extend(self.outline_marks(cx));
        marks.extend(self.pair_mark());
        marks.extend(self.comparison_marks());
        marks.extend(self.proposal_marks());
        BoardLook {
            visible: self.visible_layers().collect(),
            active: design.facts.copper.get(shows.layer).copied().unwrap_or(LayerId(0)),
            mode: match shows.others {
                OtherLayers::Show => LayerMode::All,
                OtherLayers::Dim => LayerMode::Dim(dim),
                OtherLayers::Grey => LayerMode::Grey(dim),
                OtherLayers::Mono => LayerMode::Mono(dim),
                OtherLayers::Hide => LayerMode::Only,
            },
            strengths: Strengths {
                tracks,
                pads,
                vias,
                areas: self.areas_on_show(),
                outlines: usual.outlines,
            },
            exact: self.settings.exact_shapes,
            front: self.settings.seeing.front_now(),
            rest: self.settings.seeing.rest_drawn(),
            theme: Arc::new(self.flat_theme(&design.board, &design.facts.copper)),
            net_colours: self.net_colours(),
            grid: Some(Grid {
                step: grid.step,
                origin: grid.origin,
                lines: false,
            }),
            names: on("names"),
            part_names: on("refs"),
            unnamed: self.part_names.unnamed(),
            flipped: shows.flipped,
            selected: {
                let outlined = self.outlined().into_iter().chain(self.picked_pads());
                Arc::new(outlined.chain(self.pair_for_rules()).collect())
            },
            hovered: match self.pointer.over {
                Some(Thing::Board(i)) => Some(i),
                _ => None,
            },
            traced: self.traced_nets(),
            version: self.editing.version,
            pulled: self.editing.pulled,
            ratsnest: match &self.connections {
                Some(c) if shows_ratsnest => c.ratsnest.clone(),
                _ => Arc::default(),
            },
            shows_ratsnest,
            flags: match self.view {
                View::Simulate => Arc::default(),
                _ => self.flags_on(DrawingId::Board),
            },
            faults: match self.view {
                View::Simulate => Arc::default(),
                _ => self.faults(),
            },
            marks,
            laying: self.laying(),
            landed: self.landed(),
            shading: self.clearance_shade(),
            still: cx.reduce_motion(),
        }
    }

    /// How strong copper areas are. While the board is watched as it is routed they step back, as they do for a track
    /// laid by hand: they are filled anew only at the end, and would hide the tracks laid through them until then.
    pub(crate) fn areas_on_show(&self) -> f32 {
        let [_, _, _, areas, _] = self.board_shows.strength;
        let left = if self.watched().is_some() { UNDER_WAY } else { 1. };
        areas * Strengths::default().areas * left
    }

    /// The nets with a line round all of their copper: the one that is lit, and the one the pointer is over unless
    /// something is being done to the board.
    fn traced_nets(&self) -> Vec<NetId> {
        let mut nets: Vec<_> = self.selected_net().into_iter().collect();
        let is_free = self.tool == "select" && self.editing.carried.is_none() && self.view != View::Simulate;
        if self.settings.seeing.traces_nets
            && is_free
            && let Some(Thing::Board(item @ (Item::Track(_) | Item::Via(_) | Item::Pad(..)))) = self.pointer.over
        {
            nets.push(item.net(&self.design.board));
        }
        nets.retain(|net| *net != NetId::NONE);
        nets.dedup();
        nets
    }

    pub(crate) fn board_theme(&self) -> Theme {
        self.theme_of_board(&self.design.board, &self.design.facts.copper)
    }

    /// The same for the drawing people work on, which has a ground of its own that copper stands out from.
    fn flat_theme(&self, board: &Board, copper: &[LayerId]) -> Theme {
        let Theme { ground, grid, .. } = self.stock_theme(board);
        Theme {
            ground,
            grid,
            ..self.theme_of_board(board, copper)
        }
    }

    /// What the board lies on in the drawing.
    pub(crate) fn ground_of_board(&self) -> Hsla {
        shown(self.stock_theme(&self.design.board).ground)
    }

    fn stock_theme(&self, board: &Board) -> Theme {
        if self.theme.dark {
            Theme::dark(board)
        } else {
            Theme::light(board)
        }
    }

    /// The colours of any board. `copper` are its copper layers from the top.
    pub(crate) fn theme_of_board(&self, board: &Board, copper: &[LayerId]) -> Theme {
        let theme = &self.theme;
        let mut to = self.stock_theme(board);
        to.ground = colour(theme.ground);
        to.grid = colour(theme.frame);
        to.ink = colour(theme.ink);
        to.faint = colour(theme.ink3);
        to.gold = colour(theme.gold);
        to.error = colour(theme.err);
        to.warning = colour(theme.warn);
        to.added = colour(theme.ok);
        to.action = colour(theme.act);
        for (i, l) in copper.iter().enumerate() {
            if let Some(c) = to.layers.get_mut(l.0 as usize) {
                *c = colour(hex(self.settings.looks.layer(i, copper.len())));
            }
        }
        to
    }

    /// The colour that drawings of the board have for a kind of layer.
    pub(crate) fn colour_of_kind(&self, kind: LayerKind) -> Hsla {
        let mut layers = self.design.board.layers.iter().zip(self.board_theme().layers);
        let own = layers.find(|(l, _)| l.kind == kind);
        own.map_or(self.theme.ink3, |(_, c)| shown(c).opacity(1.))
    }

    /// The colour of pads that go through the board.
    pub(crate) fn ring_colour(&self) -> Hsla {
        shown(self.board_theme().ring)
    }

    pub(crate) fn selected_items(&self) -> Arc<Vec<Item>> {
        if let Some(mut outlines) = self.outlines_to_place() {
            outlines.extend(self.first_pads());
            return Arc::new(outlines);
        }
        Arc::new(match &self.selection {
            Selection::Nothing => self.chosen_items(),
            _ => self.selected_on_board().into_iter().map(drawn).collect(),
        })
    }
}
