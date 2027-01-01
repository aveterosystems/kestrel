//! The shortest tree through the pads of a net, which is how long its tracks are at least.

use ecad_model::{Board, NetId, Point};
use ecad_nets::is_ground;

/// Whether the net takes tracks. Ground is left out, as an area or a via joins it anywhere.
pub(super) fn joins(board: &Board, net: NetId) -> bool {
    let name = board.nets.get(net.0 as usize).map(|net| &*net.name);
    net != NetId::NONE && !name.is_none_or(is_ground)
}

/// The length of the shortest tree through places, by Prim's algorithm.
pub(super) fn tree(places: &[Point]) -> f64 {
    let Some((first, rest)) = places.split_first() else {
        return 0.0;
    };
    let mut left: Vec<(f64, Point)> = rest.iter().map(|at| (first.distance(*at), *at)).collect();
    let mut length = 0.0;
    while let Some(n) = (0..left.len()).min_by(|a, b| left[*a].0.total_cmp(&left[*b].0)) {
        let (far, at) = left.swap_remove(n);
        length += far;
        left.iter_mut()
            .for_each(|(near, other)| *near = near.min(at.distance(*other)));
    }
    length
}
