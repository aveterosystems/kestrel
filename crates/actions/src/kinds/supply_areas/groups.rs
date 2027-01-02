//! The pads of a supply that lie together: a pin of a chip, its capacitors and what else takes the supply there. P. Salmony
//! joins each such group with a small area on the boards of Phil's Lab, and brings the supply to it with a via or two.

use ecad_model::{Board, MM, NetId, Nm, Point};
use ecad_route::SupplyNet;
use ecad_rules::shape::pad_centre;

/// Pads with less than this between them are in one group.
const NEAR: Nm = 3 * MM / 2;

struct Place {
    pad: (u32, u32),
    at: Point,
    /// Half of its longer side.
    reach: Nm,
}

/// Each group as a net of its own, for those with two parts or more.
pub(super) fn groups(board: &Board, nets: &[NetId]) -> Vec<SupplyNet> {
    let of = |&net: &NetId| {
        let mut left = pads(board, net);
        let mut groups = Vec::new();
        while let Some(first) = left.pop() {
            let mut group = vec![first];
            let mut next = 0;
            while next < group.len() {
                let is_near = |other: &mut Place| is_near(&group[next], other);
                let near: Vec<Place> = left.extract_if(.., is_near).collect();
                group.extend(near);
                next += 1;
            }
            groups.push(group);
        }
        groups.retain(|group| group.iter().any(|place| place.pad.0 != group[0].pad.0));
        groups.into_iter().map(move |group| SupplyNet {
            net,
            amps: 0.0,
            carrying: group.into_iter().map(|place| place.pad).collect(),
        })
    };
    nets.iter().flat_map(of).collect()
}

fn is_near(one: &Place, other: &Place) -> bool {
    one.at.distance(other.at) < (one.reach + other.reach + NEAR) as f64
}

/// The pads of a net for soldering on a side that no area of it joins yet.
fn pads(board: &Board, net: NetId) -> Vec<Place> {
    let areas = board.zones.iter().filter(|zone| zone.net == net && !zone.teardrop);
    let areas: Vec<_> = areas
        .map(|zone| ecad_rules::shape::Area::new(zone.outline.clone()))
        .collect();
    let parts = (0..).zip(board.footprints.iter());
    let all = parts.flat_map(|(n, part)| (0..).zip(&part.pads).map(move |(pad, own)| (n, pad, own, &part.place)));
    let own = all.filter(|(_, _, pad, _)| pad.net == net && pad.drill.is_none());
    let places = own.map(|(part, pad, own, place)| Place {
        pad: (part, pad),
        at: pad_centre(own, place),
        reach: own.size.0.max(own.size.1) / 2,
    });
    places
        .filter(|place| !areas.iter().any(|area| area.contains(place.at)))
        .collect()
}
