//! A round solid by its outline from the side, as a lathe turns it: real cylinders and cones, not facets, so that
//! mechanical CAD finds its axis and its diameter.

use glam::{DAffine3, DVec3};

use super::records::{Records, list, real};

/// Writes the solid about the z axis of `to`, and gives its number. `rings` are heights that go up with the radius at
/// each, in millimetres. `None` when it has no size.
pub(super) fn turned(records: &mut Records, rings: &[[f64; 2]], to: DAffine3) -> Option<u32> {
    let (first, last) = (rings.first()?, rings.last()?);
    if rings.len() < 2 || rings.iter().any(|ring| ring[1] <= 0.0) || rings.windows(2).any(|w| w[1][0] <= w[0][0]) {
        return None;
    }
    let (up, across) = (to.transform_vector3(DVec3::Z), to.transform_vector3(DVec3::X));
    let at = |z: f64, r: f64| to.transform_point3(DVec3::new(r, 0.0, z));
    let circles: Vec<(u32, u32)> = rings
        .iter()
        .map(|[z, r]| {
            let vertex = records.vertex(at(*z, *r));
            let frame = records.axis(at(*z, 0.0), up, across);
            let circle = records.add(&format!("CIRCLE('',#{frame},{})", real(*r)));
            (
                vertex,
                records.add(&format!("EDGE_CURVE('',#{vertex},#{vertex},#{circle},.T.)")),
            )
        })
        .collect();
    let mut faces = vec![];
    for (pair, edges) in rings.windows(2).zip(circles.windows(2)) {
        let ([low, high], [(from, below), (upto, above)]) = ([pair[0], pair[1]], [edges[0], edges[1]]);
        let seam = records.line_edge((from, at(low[0], low[1])), (upto, at(high[0], high[1])));
        // A cone is measured from its narrow end, which can be below or above.
        let (frame, surface) = match (high[1] - low[1]).abs() < 1e-9 {
            true => (
                records.axis(at(low[0], 0.0), up, across),
                format!("CYLINDRICAL_SURFACE('',#@,{})", real(low[1])),
            ),
            false => {
                let grows = high[1] > low[1];
                let (narrow, way) = if grows { (low, up) } else { (high, -up) };
                let angle = ((high[1] - low[1]).abs() / (high[0] - low[0])).atan();
                let frame = records.axis(at(narrow[0], 0.0), way, across);
                (frame, format!("CONICAL_SURFACE('',#@,{},{angle:.9})", real(narrow[1])))
            }
        };
        let surface = records.add(&surface.replace('@', &frame.to_string()));
        let sides = [(below, true), (seam, true), (above, false), (seam, false)];
        faces.push(face(records, surface, &sides));
    }
    for (ring, edge, way) in [(first, circles[0].1, -1.0), (last, circles[circles.len() - 1].1, 1.0)] {
        let frame = records.axis(at(ring[0], 0.0), up * way, across);
        let plane = records.add(&format!("PLANE('',#{frame})"));
        faces.push(face(records, plane, &[(edge, way > 0.0)]));
    }
    let shell = records.add(&format!("CLOSED_SHELL('',{})", list(&faces)));
    Some(records.add(&format!("MANIFOLD_SOLID_BREP('',#{shell})")))
}

/// A face with one ring of edges, each with whether it runs its own way.
fn face(records: &mut Records, surface: u32, edges: &[(u32, bool)]) -> u32 {
    let oriented: Vec<u32> = edges
        .iter()
        .map(|(edge, same)| {
            let way = if *same { ".T." } else { ".F." };
            records.add(&format!("ORIENTED_EDGE('',*,*,#{edge},{way})"))
        })
        .collect();
    let ring = records.add(&format!("EDGE_LOOP('',{})", list(&oriented)));
    let bound = records.add(&format!("FACE_OUTER_BOUND('',#{ring},.T.)"));
    records.add(&format!("ADVANCED_FACE('',(#{bound}),#{surface},.T.)"))
}
