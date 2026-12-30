//! Which parts to draw, and in how much detail.

use std::{ops::Range, sync::Arc};

use glam::DVec3;

use super::{
    Renderer, UNPLACED,
    standing::{Instance, Stand},
};
use crate::three::{
    frame::Frame,
    parts::GpuShape,
    shape::{LEVELS, STRAY},
    view::{Quality, View},
};

/// Shapes of one kind at one level of detail.
pub(super) struct Run {
    pub shape: Arc<GpuShape>,
    pub level: usize,
    pub instances: Range<u32>,
}

/// The parts of one picture.
#[derive(Default)]
pub(super) struct Chosen {
    pub runs: Vec<Run>,
    /// Parts that are not placed and plain blocks, which let light through.
    pub ghosts: Vec<Run>,
    /// Those that are selected or hovered, once more.
    pub picked: Vec<Run>,
    pub instances: Vec<Instance>,
}

impl Renderer {
    pub(super) fn choose(&self, frame: &Frame, view: &View) -> Chosen {
        let mut out = Chosen::default();
        if self.parts == 0.0 {
            return out;
        }
        let mut picks = vec![];
        for group in self.standing.runs().filter(|group| group[0].shows(view)) {
            let (runs, solid) = match (group[0].placed, group[0].plain()) {
                (true, false) => (&mut out.runs, self.parts),
                // A plain block keeps its own share of light through.
                (true, true) => (&mut out.ghosts, self.parts),
                (false, _) => (&mut out.ghosts, self.parts.min(UNPLACED)),
            };
            let mut levels: [Vec<Instance>; LEVELS] = Default::default();
            for part in group {
                let Some(level) = level(part, frame, view) else {
                    continue;
                };
                let mut instance = part.instance;
                instance.normals[0][3] *= solid;
                levels[level].push(instance);
                if let Some(selected) = self.marked.as_ref().and_then(|m| m.parts.get(&part.part)) {
                    instance.normals[1][3] = *selected as u8 as f32;
                    picks.push((part.shape.clone(), level, instance));
                }
            }
            for (level, all) in levels.iter().enumerate().filter(|(_, all)| !all.is_empty()) {
                runs.push(run(&mut out.instances, &group[0].shape, level, all));
            }
        }
        for (shape, level, instance) in picks {
            out.picked.push(run(&mut out.instances, &shape, level, &[instance]));
        }
        out
    }
}

fn run(all: &mut Vec<Instance>, shape: &Arc<GpuShape>, level: usize, own: &[Instance]) -> Run {
    let first = all.len() as u32;
    all.extend(own);
    Run {
        shape: shape.clone(),
        level,
        instances: first..all.len() as u32,
    }
}

/// How much detail a part needs, or nothing if it is out of view or too small to make out.
fn level(part: &Stand, frame: &Frame, view: &View) -> Option<usize> {
    let middle = part.middle + DVec3::new(0.0, 0.0, frame.lift(part.side));
    let scale = frame.sees(middle, part.reach)?;
    if part.reach * 2.0 * scale < 0.8 {
        return None;
    }
    // Pixels it may stray from its true shape.
    let most = if view.quality == Quality::Low { 1.6 } else { 0.6 };
    Some(STRAY.iter().rposition(|e| *e as f64 * scale < most).unwrap_or(0))
}
