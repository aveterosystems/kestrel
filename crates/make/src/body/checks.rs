//! Whether a body is right for its footprint and its drawing. What isn't is said with the figures that show it.

use ecad_model::{Footprint, Layer, to_mm};
use ecad_render::three::pads;

use super::feet::{feet, holes};
use super::pins::{Plan, named};
use super::touching::{Copy, copies};
use super::{Body, Built, Edge, Piece, PinKind};
use crate::footprint::Size;

/// How far the body can be from what the fabrication layer draws, in millimetres.
const TOLERANCE: f64 = 0.25;
/// How far a total can be out of its tolerance, for the drawings that round.
const ROUNDING: f64 = 0.05;
/// How much of a foot has to be on its pad.
const ON_PAD: f64 = 0.7;

/// What a body that passed was held against.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checked {
    /// Length, width and height as the drawing gives them, with what they are here in millimetres.
    pub totals: Vec<(Size, f64)>,
    /// What passed only because the description says why.
    pub notes: Vec<String>,
}

/// Holds a body against the footprint it was built for. `layers` are the board's. All that is wrong is said at once.
pub fn check(body: &Body, built: &Built, footprint: &Footprint, layers: &[Layer]) -> Result<Checked, Vec<String>> {
    let (mut wrong, mut checked) = (vec![], Checked::default());
    if body.solids.is_empty() {
        return Err(vec!["There's no solid. Add one first.".into()]);
    }
    totals(body, built, &mut wrong, &mut checked);
    wrong.extend(without_pins(body, footprint));
    wrong.extend(not_metal(body));
    wrong.extend(built.pieces.iter().flat_map(|piece| off_pads(piece, footprint)));
    wrong.extend(under_board(body, built, footprint));
    outline(body, built, footprint, layers, &mut wrong, &mut checked);
    wrong.extend(outside(body, built, footprint, layers));
    wrong.extend(loose(built));
    match wrong.is_empty() {
        true => Ok(checked),
        false => Err(wrong),
    }
}

fn totals(body: &Body, built: &Built, wrong: &mut Vec<String>, checked: &mut Checked) {
    let Some((sizes, _)) = &body.total else {
        wrong.push("There's no overall size. Give the total length, width and height of the drawing.".into());
        return;
    };
    // The pins under the board aren't part of any of them.
    let above = copies(built);
    let above = above.iter().flat_map(|copy| copy.corners()).filter(|p| p.z >= -1e-3);
    let all = above.fold([glam::DVec3::INFINITY, glam::DVec3::NEG_INFINITY], |[low, high], p| {
        [low.min(p), high.max(p)]
    });
    let is = [all[1].x - all[0].x, all[1].y - all[0].y, all[1].z];
    let names = [
        ("length", "along x"),
        ("width", "along y"),
        ("height", "above the board"),
    ];
    for ((size, is), (name, how)) in sizes.iter().zip(is).zip(names) {
        checked.totals.push((*size, is));
        if is < to_mm(size.least) - ROUNDING || is > to_mm(size.most) + ROUNDING {
            wrong.push(format!(
                "The total {name} is {is:.2} mm {how}, and the drawing gives {size} mm."
            ));
        }
    }
}

/// Pads that no pins are for.
fn without_pins(body: &Body, footprint: &Footprint) -> Option<String> {
    let feet = feet(footprint);
    if body.pins.iter().any(|pins| pins.pads.is_empty()) {
        return None;
    }
    let taken: Vec<String> = body
        .pins
        .iter()
        .filter_map(|pins| named(pins, &feet).ok())
        .flatten()
        .collect();
    let mut left: Vec<&str> = feet
        .iter()
        .map(|foot| &*foot.number)
        .filter(|n| !taken.iter().any(|t| t == n))
        .collect();
    left.dedup();
    (!left.is_empty()).then(|| {
        format!(
            "No pins for pad {}. Add pins for them, of the kind “none” if they have none.",
            left.join(", ")
        )
    })
}

/// Pins in the colour of a plastic.
fn not_metal(body: &Body) -> Option<String> {
    let mut there = body.pins.iter().filter(|pins| pins.kind != PinKind::Without);
    let pins = there.find(|pins| !pins.material.is_metal())?;
    Some(format!(
        "Pins can't be {}. Make them metal, gold or copper.",
        pins.material.name()
    ))
}

/// Feet that lie beside their pads.
fn off_pads(piece: &Piece, footprint: &Footprint) -> Vec<String> {
    let feet = feet(footprint);
    let is_on = |number: &str, [min, max]: Plan| {
        let on = feet.iter().filter(|foot| foot.number == number).map(|foot| {
            let shared =
                |i: usize| (max[i].min(foot.at[i] + foot.half[i]) - min[i].max(foot.at[i] - foot.half[i])).max(0.0);
            shared(0) * shared(1)
        });
        let area = (max[0] - min[0]) * (max[1] - min[1]);
        on.fold(0.0, f64::max) / area.max(1e-9)
    };
    let off = piece.pads.iter().filter_map(|(number, lies)| {
        let lies = (*lies)?;
        let part = is_on(number, lies);
        let pad = feet.iter().find(|foot| foot.number == *number)?;
        (part < ON_PAD).then(|| {
            let [min, max] = lies;
            let of = |i: usize| {
                format!(
                    "{:.2} to {:.2} (the pad: {:.2} to {:.2})",
                    min[i],
                    max[i],
                    pad.at[i] - pad.half[i],
                    pad.at[i] + pad.half[i]
                )
            };
            format!(
                "Only {:.0} % of the foot at pad {number} is on it: x {}, y {}.",
                part * 100.0,
                of(0),
                of(1)
            )
        })
    });
    // One line of a kind is enough, as the pads of a row are all off alike.
    off.take(3).collect()
}

/// Solids that go into the board where it has no hole.
fn under_board(body: &Body, built: &Built, footprint: &Footprint) -> Vec<String> {
    let holes = holes(footprint);
    let feet = feet(footprint);
    let pads = |i: usize, way: f64| {
        feet.iter()
            .map(|f| way * f.at[i] + f.half[i])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let is_beyond = |[min, max]: Plan| {
        body.over.iter().any(|edge| match edge {
            Edge::Left => max[0] < -pads(0, -1.0),
            Edge::Right => min[0] > pads(0, 1.0),
            Edge::Top => max[1] < -pads(1, -1.0),
            Edge::Bottom => min[1] > pads(1, 1.0),
        })
    };
    let all = copies(built);
    let deep = all
        .iter()
        .filter(|copy| copy.room[0].z < -0.02 && !built.pieces[copy.of.0].is_pin());
    deep.filter_map(|copy| {
        let under = copy.corners().filter(|p| p.z < -0.02);
        let plan = under.fold([[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]], |[min, max], p| {
            [[min[0].min(p.x), min[1].min(-p.y)], [max[0].max(p.x), max[1].max(-p.y)]]
        });
        let is_right = is_beyond(plan) || holes.iter().any(|hole| hole.holds(plan));
        (!is_right).then(|| {
            format!(
                "{} goes {:.2} mm into the board at x {:.2} to {:.2}, y {:.2} to {:.2}, where the footprint has no hole for it.",
                built.pieces[copy.of.0].name, -copy.room[0].z, plan[0][0], plan[1][0], plan[0][1], plan[1][1]
            )
        })
    })
    .collect()
}

/// The solids against the body that the fabrication layer draws.
fn outline(
    body: &Body,
    built: &Built,
    footprint: &Footprint,
    layers: &[Layer],
    wrong: &mut Vec<String>,
    checked: &mut Checked,
) {
    let Some(drawn) = pads::outline(footprint, layers, false) else {
        checked
            .notes
            .push("The footprint draws no body to hold it against.".into());
        return;
    };
    let is = plan(built, |piece| !piece.is_pin());
    let drawn = [[drawn.min[0], -drawn.max[1]], [drawn.max[0], -drawn.min[1]]];
    let far = (0..2).flat_map(|k| (0..2).map(move |i| (is[k][i] - drawn[k][i]).abs()));
    if far.fold(0.0, f64::max) <= TOLERANCE {
        return;
    }
    let text = |[min, max]: Plan| format!("x {:.2} to {:.2}, y {:.2} to {:.2}", min[0], max[0], min[1], max[1]);
    let how = format!("The body takes {}, and the footprint draws {}", text(is), text(drawn));
    match &body.differs {
        Some(why) => checked.notes.push(format!("{how}: {why}")),
        None => wrong.push(format!("{how}. Correct it, or say why it differs.")),
    }
}

/// What reaches out of the courtyard on a side that isn't over the edge of the board.
fn outside(body: &Body, built: &Built, footprint: &Footprint, layers: &[Layer]) -> Option<String> {
    let yard = pads::courtyard(footprint, layers)?;
    let yard = [[yard[0][0], -yard[1][1]], [yard[1][0], -yard[0][1]]];
    let is = plan(built, |_| true);
    let by = |edge: &Edge| match edge {
        Edge::Left => yard[0][0] - is[0][0],
        Edge::Right => is[1][0] - yard[1][0],
        Edge::Top => yard[0][1] - is[0][1],
        Edge::Bottom => is[1][1] - yard[1][1],
    };
    let out = Edge::ALL
        .iter()
        .filter(|edge| by(edge) > 0.01 && !body.over.contains(edge));
    let out: Vec<String> = out
        .map(|edge| format!("{:.2} mm at the {}", by(edge), edge.name()))
        .collect();
    (!out.is_empty()).then(|| {
        format!(
            "It reaches out of the courtyard by {}. Only what goes over the board's edge may: give the side that does.",
            out.join(" and ")
        )
    })
}

/// What touches nothing, and what lies inside something else.
fn loose(built: &Built) -> Vec<String> {
    let all = copies(built);
    let is_pin = |i: usize| built.pieces[all[i].of.0].is_pin();
    let touching: Vec<Vec<usize>> = (0..all.len())
        .map(|i| {
            let near = (0..all.len()).filter(|k| *k != i && !(is_pin(i) && is_pin(*k)));
            near.filter(|k| all[i].touches(&all[*k])).collect()
        })
        .collect();
    // From what stands on the board on, all that is joined to it stands too.
    let mut stands: Vec<bool> = (0..all.len()).map(|i| is_pin(i) || all[i].room[0].z <= 0.02).collect();
    let mut next: Vec<usize> = (0..all.len()).filter(|i| stands[*i]).collect();
    while let Some(i) = next.pop() {
        for k in &touching[i] {
            if !std::mem::replace(&mut stands[*k], true) {
                next.push(*k);
            }
        }
    }
    let mut wrong = vec![];
    for (i, copy) in all.iter().enumerate() {
        let piece = &built.pieces[copy.of.0];
        if is_pin(i) {
            if touching[i].is_empty() {
                wrong.push(format!(
                    "The pin at pad {} doesn't touch the body: it ends {}.",
                    piece.pads[copy.of.1].0,
                    room(copy)
                ));
            }
        } else if !stands[i] {
            wrong.push(format!(
                "{} floats: it takes {} and touches nothing that stands on the board.",
                piece.name,
                room(copy)
            ));
        } else if let Some(other) = all
            .iter()
            .find(|other| other.of.0 != copy.of.0 && copy.is_inside(other))
        {
            let other = &built.pieces[other.of.0].name;
            wrong.push(format!(
                "{} can't be seen: it's wholly inside {}. Cut a hole for it, or leave it out.",
                piece.name,
                other.to_lowercase()
            ));
        }
    }
    wrong.dedup();
    wrong.truncate(6);
    wrong
}

fn room(copy: &Copy) -> String {
    let [low, high] = copy.room;
    format!(
        "x {:.2} to {:.2}, y {:.2} to {:.2}, z {:.2} to {:.2}",
        low.x, high.x, -high.y, -low.y, low.z, high.z
    )
}

/// The room some pieces take seen from above, with y down.
fn plan(built: &Built, is_in: impl Fn(&Piece) -> bool) -> Plan {
    let [low, high] = built.reach(is_in);
    [[low.x, -high.y], [high.x, -low.y]]
}
