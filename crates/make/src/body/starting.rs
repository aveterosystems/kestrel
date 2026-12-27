//! Going on from one of the program's own generic models: its boxes and cylinders, and pins by its family.

use ecad_model::{Footprint, Layer, Nm, mm, to_mm};
use ecad_render::three::{
    Generic, Sizes,
    pads::{self, Outline},
};

use super::feet::{Foot, feet};
use super::{Axis, Body, Built, Figure, Form, Material, Origin, PinKind, Pins, Shape, Solid};
use crate::footprint::Size;

/// A body like a generic model. All of its sizes are assumed until somebody gives their source. Where the main part of the
/// model is neither a box nor a cylinder, one solid as big as the body that the footprint draws stands for it.
pub fn from_generic(generic: &Generic, footprint: &Footprint, layers: &[Layer]) -> Body {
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
    if let Some(drawn) = pads::outline(footprint, layers, false).filter(|drawn| !covers(&body.solids, drawn)) {
        body.solids = vec![on_drawn(&drawn, generic.sizes.height)];
    }
    body.pins = pins(generic, &body.solids, &feet(footprint));
    if let Ok(built) = Built::of(&body, footprint) {
        let [low, high] = built.reach(|_| true);
        let sizes =
            [high.x - low.x, high.y - low.y, high.z].map(|size| Size::exactly(mm((size * 100.0).round() / 100.0)));
        body.total = Some((sizes, 0));
    }
    body
}

/// Whether one of the solids takes at least half of what the footprint draws.
fn covers(solids: &[Solid], drawn: &Outline) -> bool {
    let area = |size: [f64; 2]| size[0] * size[1];
    let whole = area([0, 1].map(|i| drawn.max[i] - drawn.min[i]));
    solids
        .iter()
        .any(|solid| area([0, 1].map(|i| to_mm(solid.shape.size[i].is))) >= whole / 2.0)
}

fn on_drawn(drawn: &Outline, height: Nm) -> Solid {
    let middle = |i: usize| (drawn.min[i] + drawn.max[i]) / 2.0;
    let size = |i: usize| figure(mm(drawn.max[i] - drawn.min[i]));
    Solid {
        shape: Shape {
            form: if drawn.round { Form::Cylinder } else { Form::Box },
            at: [figure(mm(middle(0))), figure(mm(-middle(1))), figure(0)],
            size: [size(0), size(1), figure(height)],
            ..Default::default()
        },
        ..Default::default()
    }
}

fn figure(is: Nm) -> Figure {
    Figure::new(is, 0)
}

/// Straight pins through the holes, and what the family has on its other pads.
fn pins(generic: &Generic, solids: &[Solid], feet: &[Foot]) -> Vec<Pins> {
    let sizes = &generic.sizes;
    let mut all = vec![];
    // One line for each size of hole.
    let mut widths: Vec<(Nm, Vec<String>)> = vec![];
    // A pin's line names its pads by number, so a number that is also on a pad without a hole can't have straight pins.
    let is_flat_too = |number: &str| feet.iter().any(|foot| foot.hole.is_none() && foot.number == number);
    for foot in feet {
        let Some(hole) = foot.hole.filter(|_| !is_flat_too(&foot.number)) else {
            continue;
        };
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
    let wings = generic.has_wings().then(|| wings(sizes, solids, &flat)).flatten();
    match (wings, flat.first()) {
        (Some(wings), _) => all.extend(wings),
        (None, Some(first)) => {
            let pads = if all.is_empty() { vec![] } else { numbers_of(&flat) };
            all.push(ends(solids, first, pads));
        }
        (None, None) => {}
    }
    all
}

fn numbers_of(feet: &[&Foot]) -> Vec<String> {
    feet.iter().map(|foot| foot.number.clone()).collect()
}

/// What is on the pads of a part without leads: its own ends, which are among the solids, or contacts below it.
fn ends(solids: &[Solid], first: &Foot, pads: Vec<String>) -> Pins {
    let has_ends = solids
        .iter()
        .any(|solid| solid.material.is_metal() && solid.shape.at[2].is <= mm(0.02));
    let under = solids.iter().map(|solid| to_mm(solid.shape.at[2].is)).reduce(f64::min);
    let [long, wide] = long_and_wide(first);
    Pins {
        kind: if has_ends { PinKind::Without } else { PinKind::Flat },
        material: Material::Metal,
        pads,
        size: match has_ends {
            true => vec![],
            false => figures(&[wide * 0.7, long * 0.8, under.unwrap_or_default().max(0.1)]),
        },
        ..Default::default()
    }
}

/// Gull wings with their feet in the middle of the pads beside the body, if there is room for them. Pads below it have
/// none.
fn wings(sizes: &Sizes, solids: &[Solid], flat: &[&Foot]) -> Option<Vec<Pins>> {
    let area = |solid: &&Solid| to_mm(solid.shape.size[0].is) * to_mm(solid.shape.size[1].is);
    let body = solids.iter().max_by(|a, b| area(a).total_cmp(&area(b)))?;
    let half = [0, 1].map(|axis| to_mm(body.shape.size[axis].is) / 2.0);
    let out = |foot: &Foot, axis: usize| (foot.at[axis] - to_mm(body.shape.at[axis].is)).abs();
    let beyond = |foot: &Foot| [0, 1].map(|axis| out(foot, axis) - half[axis]);
    let (beside, below): (Vec<&Foot>, Vec<&Foot>) =
        flat.iter().partition(|foot| beyond(foot).iter().any(|by| *by > 0.0));
    let [long, wide] = long_and_wide(beside.first()?);
    // How far the middle of the feet is from that of the body, for each side that has some.
    let reach = [0, 1].map(|axis| {
        let of_axis = beside
            .iter()
            .filter(|foot| beyond(foot)[axis] >= beyond(foot)[1 - axis]);
        of_axis.map(|foot| out(foot, axis)).reduce(f64::min)
    });
    let room = (0..2).filter_map(|axis| Some((reach[axis]? - half[axis] - 0.1) * 2.0));
    let foot = Some(room.fold(long * 0.4, f64::min)).filter(|foot| *foot >= 0.1)?;
    let known = sizes.span.map(to_mm);
    let tips = [0, 1].map(|axis| {
        let on_pads = reach[axis]? * 2.0 + foot;
        let is_fit = |span: &f64| span / 2.0 - foot >= half[axis] + 0.1 && (span - on_pads).abs() < foot;
        Some(known.filter(is_fit).unwrap_or(on_pads))
    });
    let mut all = vec![Pins {
        kind: PinKind::Gull,
        material: Material::Metal,
        pads: if below.is_empty() { vec![] } else { numbers_of(&beside) },
        size: figures(&[wide * 0.7, 0.15]),
        out: figure(mm((to_mm(sizes.height) * 40.0).round() / 100.0)),
        foot: figures(&[foot])[0],
        span: figures(&[
            tips[0].or(tips[1]).unwrap_or_default(),
            tips[1].or(tips[0]).unwrap_or_default(),
        ]),
        ..Default::default()
    }];
    if !below.is_empty() {
        all.push(Pins {
            kind: PinKind::Without,
            material: Material::Metal,
            ..Default::default()
        });
    }
    Some(all)
}

fn long_and_wide(foot: &Foot) -> [f64; 2] {
    let [x, y] = foot.half;
    [x.max(y) * 2.0, x.min(y) * 2.0]
}

/// In whole hundredths of a millimetre.
fn figures(all: &[f64]) -> Vec<Figure> {
    all.iter()
        .map(|size| figure(mm((size * 100.0).round() / 100.0)))
        .collect()
}
