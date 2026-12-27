//! Going on from one of the program's own generic models: its boxes and cylinders, and pins by its family.

use ecad_model::{Footprint, Nm, mm, to_mm};
use ecad_render::three::{Family, Generic};

use super::feet::{Foot, feet};
use super::{Axis, Body, Built, Figure, Form, Material, Origin, PinKind, Pins, Shape, Solid};
use crate::footprint::Size;

/// A body like a generic model. All of its sizes are assumed until somebody gives their source.
pub fn from_generic(generic: &Generic, footprint: &Footprint) -> Body {
    let why = format!("from the generic model, {}", generic.family.name());
    let mut body = Body {
        sources: vec![Origin::Assumed(why)],
        ..Default::default()
    };
    for plain in generic.plain() {
        let size: [Nm; 3] = std::array::from_fn(|i| mm(plain.max[i] - plain.min[i]));
        if size.contains(&0) {
            continue;
        }
        let middle = |i: usize| (plain.min[i] + plain.max[i]) / 2.0;
        body.solids.push(Solid {
            material: Material::near(plain.colour),
            shape: Shape {
                form: if plain.is_round { Form::Cylinder } else { Form::Box },
                along: Axis::ALL[plain.along.min(2)],
                at: [middle(0), -middle(1), plain.min[2]].map(|at| figure(mm(at))),
                size: size.map(figure),
                chamfer: figure(mm(plain.chamfer)),
                ..Default::default()
            },
            ..Default::default()
        });
    }
    body.pins = pins(generic, &feet(footprint));
    if let Ok(built) = Built::of(&body, footprint) {
        let [low, high] = built.reach(|_| true);
        let sizes =
            [high.x - low.x, high.y - low.y, high.z].map(|size| Size::exactly(mm((size * 100.0).round() / 100.0)));
        body.total = Some((sizes, 0));
    }
    body
}

fn figure(is: Nm) -> Figure {
    Figure::new(is, 0)
}

/// Straight pins through the holes, and what the family has on its other pads.
fn pins(generic: &Generic, feet: &[Foot]) -> Vec<Pins> {
    let sizes = &generic.sizes;
    let figures = |all: &[f64]| {
        all.iter()
            .map(|size| figure(mm((size * 100.0).round() / 100.0)))
            .collect::<Vec<_>>()
    };
    let mut all = vec![];
    // One line for each size of hole.
    let mut widths: Vec<(Nm, Vec<String>)> = vec![];
    for foot in feet {
        let Some(hole) = foot.hole else { continue };
        let width = mm((hole.size[0].min(hole.size[1]) * 0.7 * 20.0).floor() / 20.0);
        match widths.iter_mut().find(|(known, _)| *known == width) {
            Some((_, pads)) if !pads.contains(&foot.number) => pads.push(foot.number.clone()),
            Some(_) => {}
            None => widths.push((width, vec![foot.number.clone()])),
        }
    }
    for (width, pads) in widths {
        all.push(Pins {
            material: Material::Metal,
            pads,
            size: vec![figure(width)],
            below: figure(mm(3.4)),
            up: figure(sizes.height / 4),
            ..Default::default()
        });
    }
    let flat: Vec<&Foot> = feet.iter().filter(|foot| foot.hole.is_none()).collect();
    let Some(first) = flat.first() else { return all };
    let long = first.half[0].max(first.half[1]) * 2.0;
    let wide = first.half[0].min(first.half[1]) * 2.0;
    let span = sizes.span.map(to_mm);
    let is_gull = matches!(generic.family, Family::Sot | Family::Soic | Family::Ssop | Family::Qfp);
    let mut rest = Pins {
        kind: if is_gull { PinKind::Gull } else { PinKind::Flat },
        material: Material::Metal,
        pads: if all.is_empty() {
            vec![]
        } else {
            flat.iter().map(|foot| foot.number.clone()).collect()
        },
        size: figures(&[wide * 0.7, long * 0.8, 0.1]),
        ..Default::default()
    };
    if is_gull {
        let height = to_mm(sizes.height);
        rest.size = figures(&[wide * 0.7, 0.15]);
        rest.out = figure(mm((height * 40.0).round() / 100.0));
        rest.foot = figures(&[long * 0.4])[0];
        rest.span = span.map(|span| figures(&[span])).unwrap_or_default();
    }
    all.push(rest);
    all
}
