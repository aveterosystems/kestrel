//! A step on the board.

use std::sync::Arc;

use ecad_canvas::wgpu::{Device, Queue};
use ecad_compare::passage::BoardPassage;
use ecad_connect::Connectivity;
use ecad_edit::{Item as Placed, around, body};
use ecad_model::{Board, Rect};
use ecad_render::{GpuPatch, GpuScene, Item, Patch, Ratsnest, Scene};

use super::{
    Reel,
    joins::{Join, Joins},
};
use crate::{
    design::{Design, connections::Connections},
    drawings::card::Card,
    workspace::drawn,
};

/// A board, the one after it, and what is still to route on each.
pub(crate) struct BoardStep {
    pub before: Board,
    pub joins: Vec<Join>,
    pub after: Arc<Design>,
    /// `None` to have it worked out.
    pub joins_after: Option<Vec<Join>>,
}

pub(crate) struct BoardReel {
    scene: Arc<GpuScene>,
    outline: Rect,
    /// The step moment by moment. Without one there is nothing to watch.
    way: Option<Way>,
    /// What is on show of it. `None` once it is over.
    now: Option<Arc<Moment>>,
    coming: Option<Card<Arc<Moment>>>,
    end: Arc<Ratsnest>,
}

#[derive(Clone)]
struct Way {
    scene: Arc<Scene>,
    passage: Arc<BoardPassage>,
    joins: Arc<Joins>,
    changed: Arc<Vec<Item>>,
}

/// The board at one moment, on the graphics card.
struct Moment {
    patch: Arc<GpuPatch>,
    ratsnest: Arc<Ratsnest>,
}

impl Reel for BoardReel {
    type Step = BoardStep;

    fn make(step: BoardStep, device: &Device, queue: &Queue) -> Result<Self, String> {
        let design = &step.after;
        let [before, after] = [&step.before, &design.board].map(|board| design.fitted(board));
        let joins_after = step.joins_after.unwrap_or_else(|| {
            let connections = Connections::new(Connectivity::new(&after), &after);
            connections.joins().collect()
        });
        let scene = Arc::new(Scene::build(&after));
        let way = BoardPassage::new(&before, &after).map(|passage| Way {
            joins: Arc::new(Joins::new(&passage, [&before, &after], &step.joins, &joins_after)),
            changed: Arc::new(passage.changed().into_iter().map(drawn).collect()),
            passage: Arc::new(passage),
            scene: scene.clone(),
        });
        let now = way.as_ref().map(|way| way.at(0., device, queue)).transpose()?;
        let parts = (0..after.footprints.len() as u32).map(|part| body(&after, Placed::Footprint(part)));
        // Parts that have no place yet lie beside the board.
        let outline = scene.outline.union(around(parts));
        let made = GpuScene::new(device, queue, scene).map_err(|why| why.to_string())?;
        Ok(Self {
            scene: Arc::new(made),
            outline,
            end: match &way {
                Some(way) => way.joins.end(),
                None => Arc::new(Ratsnest::new(joins_after)),
            },
            now,
            way,
            coming: None,
        })
    }

    fn joined(first: BoardStep, second: BoardStep) -> BoardStep {
        BoardStep {
            before: first.before,
            joins: first.joins,
            ..second
        }
    }

    fn go_to(&mut self, seconds: f64, device: &Device, queue: &Queue) {
        let Some(way) = &self.way else { return };
        if seconds >= way.passage.seconds() {
            (self.now, self.coming) = (None, None);
            return;
        }
        if let Some(mut coming) = self.coming.take() {
            coming.poll();
            match coming {
                Card::Waiting(_) => return self.coming = Some(coming),
                Card::Here(moment) => self.now = Some(moment),
                Card::Failed(_) => self.now = None,
            }
        }
        let (way, device, queue) = (way.clone(), device.clone(), queue.clone());
        self.coming = Some(Card::make(move || way.at(seconds, &device, &queue)));
    }

    fn is_over(&self) -> bool {
        self.now.is_none()
    }
}

impl BoardReel {
    pub(crate) fn scene(&self) -> Arc<GpuScene> {
        self.scene.clone()
    }

    /// The box round all there is in the end.
    pub(crate) fn outline(&self) -> Rect {
        self.outline
    }

    pub(crate) fn patch(&self) -> Option<Arc<GpuPatch>> {
        self.now.as_ref().map(|now| now.patch.clone())
    }

    /// The connections still to route.
    pub(crate) fn ratsnest(&self) -> Arc<Ratsnest> {
        self.now.as_ref().map_or(&self.end, |now| &now.ratsnest).clone()
    }
}

impl Way {
    fn at(&self, seconds: f64, device: &Device, queue: &Queue) -> Result<Arc<Moment>, String> {
        let (board, there) = self.passage.at(seconds);
        let ratsnest = self.joins.at(seconds, &board, &there);
        let there: Vec<Item> = there.into_iter().map(drawn).collect();
        let patch = Arc::new(Patch::new(&self.scene, &board, &self.changed, &there, &[]));
        let patch = GpuPatch::new(device, queue, patch).map_err(|why| why.to_string())?;
        Ok(Arc::new(Moment {
            patch: Arc::new(patch),
            ratsnest,
        }))
    }
}
