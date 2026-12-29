//! Showing how the design got from one state to another.

use std::sync::Arc;

use ecad_connect::Connectivity;
use ecad_edit::schematic::Change;
use ecad_model::Board;
use gpui::Context;

use super::{BoardStep, SheetStep};
use crate::{
    design::{Design, connections::Connections},
    drawings::DrawingId,
    workspace::{View, Workspace},
};

/// A state of the design, with what is still to route on its board if that is known.
#[derive(Clone)]
pub(crate) struct Snapshot {
    pub design: Arc<Design>,
    pub connections: Option<Arc<Connections>>,
}

/// What a step changes of what is drawn.
pub(crate) struct Changes {
    pub board: bool,
    /// The sheets, by their place among the sheets of the later state.
    pub sheets: Vec<usize>,
}

impl Snapshot {
    /// The same with its board as it stands in the middle of some work, and what is left to route on that.
    pub(crate) fn with(self, board: Board) -> Self {
        let connections = Connections::new(Connectivity::new(&board), &board);
        let mut design = Design::clone(&self.design);
        design.board = board;
        Self {
            design: Arc::new(design),
            connections: Some(Arc::new(connections)),
        }
    }

    pub(crate) fn changes_to(&self, after: &Self) -> Changes {
        let (from, to) = (&self.design, &after.design);
        let sheets = match Arc::ptr_eq(&from.schematic, &to.schematic) {
            true => vec![],
            false => Change::between(&from.schematic, &to.schematic).touched,
        };
        Changes {
            board: to.board.is_drawn() && to.has_board && !(from.has_board && looks_the_same(&from.board, &to.board)),
            sheets: sheets.into_iter().map(|sheet| sheet as usize).collect(),
        }
    }

    /// A board that nobody has begun is empty, whatever parts the schematic has for it.
    fn board(&self) -> Board {
        match self.design.has_board {
            true => self.design.board.clone(),
            false => Board {
                layers: self.design.board.layers.clone(),
                nets: self.design.board.nets.clone(),
                ..Board::default()
            },
        }
    }

    fn board_step_to(&self, after: &Self) -> BoardStep {
        let joins = |snapshot: &Self| snapshot.connections.as_ref().map(|all| all.joins().collect());
        let before = self.board();
        BoardStep {
            joins: match self.design.has_board {
                true => joins(self).unwrap_or_default(),
                false => vec![],
            },
            before,
            joins_after: joins(after),
            after: after.design.clone(),
        }
    }
}

/// Lists that nobody changed are shared.
fn looks_the_same(a: &Board, b: &Board) -> bool {
    Arc::ptr_eq(&a.tracks, &b.tracks)
        && Arc::ptr_eq(&a.vias, &b.vias)
        && Arc::ptr_eq(&a.zones, &b.zones)
        && Arc::ptr_eq(&a.footprints, &b.footprints)
        && Arc::ptr_eq(&a.shapes, &b.shapes)
        && Arc::ptr_eq(&a.texts, &b.texts)
        && Arc::ptr_eq(&a.layers, &b.layers)
}

impl Workspace {
    /// The user's design, or the one on show in its place.
    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot {
            design: self.design.clone(),
            connections: self.connections.clone(),
        }
    }

    /// Shows how the board got from one state to another.
    pub(crate) fn film_board(&self, before: &Snapshot, after: &Snapshot, cx: &mut Context<Self>) {
        let step = before.board_step_to(after);
        self.update_board(cx, |b| b.film.show(step));
    }

    /// The same for the sheet at a place among those of the later state.
    pub(crate) fn film_sheet(&self, before: &Snapshot, after: &Snapshot, at: usize, cx: &mut Context<Self>) {
        let (from, to) = (&before.design.schematic, &after.design.schematic);
        let Some(now) = to.instances.get(at) else { return };
        let was = from.instances.iter().find(|was| was.path == now.path);
        let was = was.and_then(|was| from.sheets.get(was.sheet)).cloned();
        let step = SheetStep {
            before: was.unwrap_or_default(),
            after: to.clone(),
            instance: at,
            style: after.design.sheet_style.clone(),
        };
        self.update_sheet(cx, |b| b.film.show(step));
    }

    /// Shows how a step that the design has just taken came about, on the drawings that can be seen. Whoever wants
    /// nothing to move sees what came of it at once, as before.
    pub(crate) fn film_from(&self, before: &Snapshot, cx: &mut Context<Self>) {
        if cx.reduce_motion() {
            return;
        }
        let after = Snapshot {
            design: self.design.clone(),
            // They are still those from before.
            connections: None,
        };
        let changes = before.changes_to(&after);
        if changes.board {
            self.film_board(before, &after, cx);
        }
        let sheet = after.design.schematic.instances.get(self.sheet);
        if sheet.is_some_and(|sheet| changes.sheets.contains(&sheet.sheet)) {
            self.film_sheet(before, &after, self.sheet, cx);
        }
        self.finish_films(cx);
    }

    /// The design is as far as the films, and is drawn itself once they have been shown.
    pub(crate) fn finish_films(&self, cx: &mut Context<Self>) {
        let is_seen = |drawing: DrawingId| match drawing {
            DrawingId::Sheet => self.view == View::Schematic || self.view == View::Split && !self.settings.layout.twin,
            _ => self.view != View::Schematic && self.drawing_in_pane(1) == DrawingId::Board,
        };
        // One that nobody sees would only begin once its drawing is on show again.
        self.update_board(cx, |b| match is_seen(DrawingId::Board) {
            true => b.film.finish(),
            false => b.film.drop_all(),
        });
        self.update_sheet(cx, |b| match is_seen(DrawingId::Sheet) {
            true => b.film.finish(),
            false => b.film.drop_all(),
        });
    }

    /// Goes on with the design itself, whatever is left to show of how it came about.
    pub(crate) fn skip_films(&self, cx: &mut Context<Self>) {
        if !self.board_canvas.read(cx).drawer().film.is_empty() {
            self.update_board(cx, |b| b.film.skip());
        }
        if !self.sheet_canvas.read(cx).drawer().film.is_empty() {
            self.update_sheet(cx, |b| b.film.skip());
        }
    }

    pub(crate) fn drop_films(&self, cx: &mut Context<Self>) {
        self.update_board(cx, |b| b.film.drop_all());
        self.update_sheet(cx, |b| b.film.drop_all());
    }
}
