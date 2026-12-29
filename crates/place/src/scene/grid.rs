//! What the places of each body are multiples of.

use ecad_model::Nm;

use super::{Kind, Want};

/// A coarse grid has parts in line and the gaps between them alike. One that has to be close to a pin or at the edge
/// has a finer one, as it would miss its limit there.
pub(super) fn grids(count: usize, wants: &[Want], grid: Nm) -> Vec<Nm> {
    let mut grids = vec![grid; count];
    for want in wants {
        let (body, finer) = match want.kind {
            Kind::Edge { body, .. } => (body, 5),
            Kind::Near {
                from, distance: 1.., ..
            } => (from.0, 2),
            _ => continue,
        };
        let own = &mut grids[body as usize];
        *own = (grid / finer).clamp(1, *own);
    }
    grids
}
