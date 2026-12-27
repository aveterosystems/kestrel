//! A shape as triangles: its outline seen along its axis, raised, with the edges at its ends cut back or rounded.
//!
//! Places here are those of a model: millimetres with y up, where the description and the footprint have it down.

use std::f64::consts::{FRAC_PI_2, TAU};

use ecad_model::to_mm;
use ecad_render::three::solid::{Solid as Loft, colour, rectangle};
use glam::{DAffine3, DQuat, DVec3};

use super::{Axis, Form, Shape};

/// A flat piece of a surface, anticlockwise seen from outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Triangle {
    pub at: [DVec3; 3],
    /// Which way the surface looks at each corner, for shading.
    pub normal: [DVec3; 3],
}

/// Sides of a cylinder.
const SIDES: usize = 48;
/// Steps of an edge or a corner that is rounded.
const STEPS: usize = 6;
/// The most corners an outline can have.
const CORNERS: usize = 200;

/// The triangles of a shape, or why it can't be.
pub(super) fn triangles(shape: &Shape) -> Result<Vec<Triangle>, String> {
    let outline = outline(shape)?;
    let long = to_mm(shape.size[shape.along as usize].is);
    let edge = shape.chamfer.is.max(shape.round.is);
    let ends = ends(shape, long);
    let reach = extent(&outline);
    let least = (reach[0][1] - reach[0][0]).min(reach[1][1] - reach[1][0]);
    if to_mm(edge) * 2.0 >= least || ends.iter().any(|z| z.0 < 0.0) || ends.windows(2).any(|w| w[1].0 < w[0].0) {
        return Err(format!("an edge of {} mm is too much for its size.", to_mm(edge)));
    }
    let rings: Vec<(f64, Vec<[f64; 2]>)> = ends
        .into_iter()
        .map(|(z, inset)| (z, ring(shape, &outline, inset)))
        .collect();
    let mut upright = Loft::default();
    upright.loft(colour::BODY, &rings, shape.form == Form::Cylinder);
    Ok(placed(upright, shape, long))
}

/// A cylinder by its heights with the radius at each, and where its axis stands, for a file that knows round things.
pub(super) fn turned(shape: &Shape) -> Option<(Vec<[f64; 2]>, DAffine3)> {
    let [width, height] = across(shape);
    if shape.form != Form::Cylinder || width != height {
        return None;
    }
    let long = to_mm(shape.size[shape.along as usize].is);
    let rings = ends(shape, long).into_iter();
    let rings = rings.map(|(z, inset)| [z, width / 2.0 - inset]).collect();
    let [x, y, z] = shape.at.map(|figure| to_mm(figure.is));
    let axis = z + height / 2.0;
    let (turn, at) = match shape.along {
        Axis::Z => (DQuat::IDENTITY, [x, -y, z]),
        Axis::X => (DQuat::from_rotation_arc(DVec3::Z, DVec3::X), [x - long / 2.0, -y, axis]),
        Axis::Y => (DQuat::from_rotation_arc(DVec3::Z, DVec3::Y), [x, -y - long / 2.0, axis]),
    };
    Some((rings, DAffine3::from_rotation_translation(turn, at.into())))
}

/// The shape where it belongs. What stands up stays as it is, and the rest is laid along its axis.
fn placed(upright: Loft, shape: &Shape, long: f64) -> Vec<Triangle> {
    let [x, y, z] = shape.at.map(|figure| to_mm(figure.is));
    let mut solid = Loft::default();
    let at = match shape.along {
        Axis::Z => {
            solid = upright;
            [x, -y, z]
        }
        Axis::X => {
            solid.lay(upright, false);
            [x - long / 2.0, -y, z]
        }
        Axis::Y => {
            solid.lay(upright, true);
            [x, -y - long / 2.0, z]
        }
    };
    let at = DVec3::from(at);
    let mesh = solid.mesh();
    let of = |v: [f32; 3]| DVec3::from(v.map(f64::from));
    let pieces = mesh.pieces.iter();
    let triangles = pieces.flat_map(|piece| {
        let corners = piece.indices.as_chunks::<3>().0.iter();
        corners.map(|t| t.map(|i| piece.vertices[i as usize]))
    });
    triangles
        .map(|t| Triangle {
            at: t.map(|v| of(v.at) + at),
            normal: t.map(|v| of(v.normal)),
        })
        .filter(|t| (t.at[1] - t.at[0]).cross(t.at[2] - t.at[0]).length() > 1e-9)
        .collect()
}

/// Its outline seen along its axis, from its place, anticlockwise.
fn outline(shape: &Shape) -> Result<Vec<[f64; 2]>, String> {
    let along = shape.along as usize;
    let needs = |axis: usize| axis == along || !matches!(shape.form, Form::Outline(_));
    if (0..3).any(|axis| needs(axis) && shape.size[axis].is <= 0) {
        return Err("every size has to be above 0.".into());
    }
    if [shape.chamfer, shape.round, shape.corners]
        .iter()
        .any(|figure| figure.is < 0)
    {
        return Err("a chamfer or a rounding can't be below 0.".into());
    }
    if shape.chamfer.is > 0 && shape.round.is > 0 {
        return Err("its edges can have a chamfer or a rounding, not both.".into());
    }
    let Form::Outline(points) = &shape.form else {
        return Ok(rectangle(middle(shape), across(shape)));
    };
    if !(3..=CORNERS).contains(&points.len()) {
        return Err(format!("an outline has 3 to {CORNERS} corners."));
    }
    let mut ring: Vec<[f64; 2]> = points
        .iter()
        .map(|p| seen(shape.along, p.map(|f| to_mm(f.is))))
        .collect();
    ring.dedup();
    let area: f64 = sides(&ring).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum();
    if crosses(&ring) || area.abs() < 1e-6 {
        return Err("its outline crosses itself or has no area.".into());
    }
    if area < 0.0 {
        ring.reverse();
    }
    Ok(ring)
}

/// Two places of a description, as the upright shape has them that is then laid along `along`.
fn seen(along: Axis, [a, b]: [f64; 2]) -> [f64; 2] {
    match along {
        Axis::X => [-a, b],
        Axis::Y => [b, a],
        Axis::Z => [a, -b],
    }
}

/// How wide a box or a cylinder is, seen along its axis.
fn across(shape: &Shape) -> [f64; 2] {
    let [x, y, z] = shape.size.map(|figure| to_mm(figure.is));
    match shape.along {
        Axis::X => [y, z],
        Axis::Y => [z, x],
        Axis::Z => [x, y],
    }
}

/// The middle of a box or a cylinder from its place, which is that of its lowest side.
fn middle(shape: &Shape) -> [f64; 2] {
    let up = to_mm(shape.size[2].is) / 2.0;
    match shape.along {
        Axis::X => [0.0, up],
        Axis::Y => [up, 0.0],
        Axis::Z => [0.0, 0.0],
    }
}

/// The heights along its axis, each with how far the outline is drawn in there.
fn ends(shape: &Shape, long: f64) -> Vec<(f64, f64)> {
    let (chamfer, round) = (to_mm(shape.chamfer.is), to_mm(shape.round.is));
    let last: Vec<(f64, f64)> = if chamfer > 0.0 {
        vec![(long - chamfer, 0.0), (long, chamfer)]
    } else if round > 0.0 {
        let step = |i: usize| FRAC_PI_2 * i as f64 / STEPS as f64;
        let at = |angle: f64| (long - round * (1.0 - angle.sin()), round * (1.0 - angle.cos()));
        (0..=STEPS).map(|i| at(step(i))).collect()
    } else {
        vec![(long, 0.0)]
    };
    // One that lies has two ends alike, and one that stands has its edges at the top.
    let mut all = match shape.along {
        Axis::Z => vec![(0.0, 0.0)],
        _ => last.iter().rev().map(|(z, inset)| (long - z, *inset)).collect(),
    };
    all.extend(last);
    all.dedup();
    all
}

/// The outline drawn in by `inset`, always with as many corners.
fn ring(shape: &Shape, outline: &[[f64; 2]], inset: f64) -> Vec<[f64; 2]> {
    let [width, height] = across(shape).map(|size| size / 2.0 - inset);
    let [x, y] = middle(shape);
    match shape.form {
        Form::Cylinder => (0..SIDES)
            .map(|i| TAU * i as f64 / SIDES as f64)
            .map(|angle| [x + width * angle.cos(), y + height * angle.sin()])
            .collect(),
        Form::Box if shape.corners.is > 0 => {
            let most = width.min(height);
            let radius = (to_mm(shape.corners.is) - inset).clamp(0.0, most);
            let corner = |quarter: usize| {
                let way = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]][quarter];
                (0..=STEPS).map(move |i| {
                    let angle = FRAC_PI_2 * (quarter as f64 + i as f64 / STEPS as f64);
                    [
                        x + way[0] * (width - radius) + radius * angle.cos(),
                        y + way[1] * (height - radius) + radius * angle.sin(),
                    ]
                })
            };
            (0..4).flat_map(corner).collect()
        }
        _ => drawn_in(outline, inset),
    }
}

/// An outline with every side moved in by `inset`.
fn drawn_in(outline: &[[f64; 2]], inset: f64) -> Vec<[f64; 2]> {
    let count = outline.len();
    let way = |a: [f64; 2], b: [f64; 2]| {
        let [x, y] = [b[0] - a[0], b[1] - a[1]];
        let long = x.hypot(y).max(1e-12);
        [x / long, y / long]
    };
    (0..count)
        .map(|i| {
            let (before, at, after) = (outline[(i + count - 1) % count], outline[i], outline[(i + 1) % count]);
            let ([ax, ay], [bx, by]) = (way(before, at), way(at, after));
            // Both sides turned by a quarter point in, and their sum to where the moved sides meet.
            let scale = inset / (1.0 + ax * bx + ay * by).max(0.1);
            [at[0] - (ay + by) * scale, at[1] + (ax + bx) * scale]
        })
        .collect()
}

fn sides(ring: &[[f64; 2]]) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
    (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]))
}

/// Whether two sides that aren't neighbours meet.
fn crosses(ring: &[[f64; 2]]) -> bool {
    let turn = |a: [f64; 2], b: [f64; 2], p: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let all: Vec<_> = sides(ring).collect();
    let meet = |(a, b): ([f64; 2], [f64; 2]), (c, d): ([f64; 2], [f64; 2])| {
        turn(a, b, c) * turn(a, b, d) < -1e-12 && turn(c, d, a) * turn(c, d, b) < -1e-12
    };
    (0..all.len()).any(|i| (i + 2..all.len()).any(|j| meet(all[i], all[j])))
}

/// How far an outline reaches along both of its axes, from the least to the most.
fn extent(ring: &[[f64; 2]]) -> [[f64; 2]; 2] {
    [0, 1].map(|axis| {
        let all = ring.iter().map(|p| p[axis]);
        [
            all.clone().fold(f64::INFINITY, f64::min),
            all.fold(f64::NEG_INFINITY, f64::max),
        ]
    })
}
