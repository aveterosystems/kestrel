//! What of a scene is in view, as runs of what the graphics card holds.

use std::ops::Range;

use crate::{
    board::{
        Scene,
        scene::{Chunk, Hidden, without},
    },
    flat::seen::Seen,
};

/// One pass's worth of a layer: runs of prims and runs of triangle corners.
#[derive(Default)]
pub(crate) struct Draws {
    pub prims: Vec<Range<u32>>,
    pub corners: Vec<Range<u32>>,
}

impl Draws {
    pub fn is_empty(&self) -> bool {
        self.prims.is_empty() && self.corners.is_empty()
    }
}

impl Seen {
    /// Adds the runs of the chunks in view, joined where one follows the last.
    pub(super) fn runs(&self, chunks: &[Chunk], out: &mut Vec<Range<u32>>) {
        for c in chunks {
            if !self.sees(c.min, c.max, c.size) {
                continue;
            }
            match out.last_mut() {
                Some(last) if last.end == c.run.start => last.end = c.run.end,
                _ => out.push(c.run.clone()),
            }
        }
    }

    /// Everything on a layer. `areas` says whether its filled areas are wanted too.
    pub fn layer(&self, scene: &Scene, layer: usize, detail: usize, areas: bool) -> Draws {
        let mut out = Draws::default();
        let Some(part) = scene.parts.get(layer) else { return out };
        self.runs(&scene.chunks[part.plain.clone()], &mut out.prims);
        self.runs(&scene.chunks[part.fine[detail].clone()], &mut out.prims);
        self.runs(&scene.mesh_chunks[part.mesh[detail].clone()], &mut out.corners);
        if areas {
            let filled = self.areas(scene, layer, detail);
            out.prims.extend(filled.prims);
            out.corners.extend(filled.corners);
        }
        out
    }

    /// The same for a layer of a scene with parts of it hidden.
    pub(super) fn shown(&self, scene: &Scene, layer: usize, detail: usize, areas: bool, hidden: &Hidden) -> Draws {
        let all = self.layer(scene, layer, detail, areas);
        Draws {
            prims: without(&all.prims, &hidden.prims),
            corners: without(&all.corners, &hidden.corners),
        }
    }

    /// Only the filled areas of a layer.
    pub fn areas(&self, scene: &Scene, layer: usize, detail: usize) -> Draws {
        let mut out = Draws::default();
        let Some(part) = scene.parts.get(layer) else { return out };
        let (edges, triangles) = &part.areas[detail];
        self.runs(&scene.chunks[edges.clone()], &mut out.prims);
        self.runs(&scene.mesh_chunks[triangles.clone()], &mut out.corners);
        out
    }
}
