//! Leads in rows along the edges of the body.
//!
//! The steps are those of KiCad's footprint generator, `src/generators/package/gullwing/footprint.py` and
//! `src/generators/package/no_lead/footprint.py`. Copyright The KiCad Librarian Team. GPL-3.0-or-later.

use ecad_model::to_mm;

use super::{Pad, check_count};
use crate::footprint::{
    Limits, Package, Size, Style,
    goals::{Goals, Table},
    lands::{Lands, Range},
};

/// The finest pitch that has the fillets of a coarse one.
const FINE: f64 = 0.625;
/// The least between a pad and the exposed one, by the note to IPC-7351 table 3-13.
const TO_EXPOSED: f64 = 0.2;

pub(super) fn pads(package: &Package, limits: &Limits, notes: &mut Vec<String>) -> Result<Vec<Pad>, String> {
    let pitch = package.pitch()?;
    for count in package.sides.iter().filter(|count| **count > 0) {
        check_count(*count)?;
    }
    // For the left and right sides, and for the bottom and top.
    let rows = match &package.land {
        Some(land) => {
            notes.push("Pads as the land pattern gives them.".into());
            let [length, width] = [land.length, land.width].map(Size::usual_mm);
            land.apart.map(|apart| ([length, width], apart.usual_mm() / 2.))
        }
        None => from_leads(package, limits, notes)?,
    };
    let places = places(package, pitch, rows);
    let count = places.len() as u32;
    let mut pads = vec![];
    for step in 0..count {
        let first = package.first.max(1) - 1;
        let place = match package.clockwise {
            true => (first + count - step) % count,
            false => (first + step) % count,
        };
        if package.is_missing(&(place + 1).to_string()) {
            continue;
        }
        let (at, size) = places[place as usize];
        pads.push(Pad::flat((pads.len() + 1).to_string(), at, size));
    }
    Ok(pads)
}

/// Every place a lead can be at, down the left side and on round the body, with the size of its pad.
fn places(package: &Package, pitch: f64, rows: [([f64; 2], f64); 2]) -> Vec<([f64; 2], [f64; 2])> {
    let mut places = vec![];
    for (side, count) in package.sides.into_iter().enumerate() {
        let ([length, width], out) = rows[side % 2];
        for n in 0..count {
            let along = (f64::from(n) - f64::from(count - 1) / 2.) * pitch;
            let (at, size) = match side {
                0 => ([-out, along], [length, width]),
                1 => ([along, out], [width, length]),
                2 => ([out, -along], [length, width]),
                _ => ([-along, -out], [width, length]),
            };
            places.push((at, size));
        }
    }
    places
}

/// Size and place of the pads at the left and right, and of those at the bottom and top.
fn from_leads(package: &Package, limits: &Limits, notes: &mut Vec<String>) -> Result<[([f64; 2], f64); 2], String> {
    let lengths = package.leads(&package.lead_length, "The length of the leads")?;
    let widths = package.leads(&package.lead_width, "The width of the leads")?;
    let goals = goals(package)?;
    notes.push(goals.said(package.density));
    let mut found = [None; 2];
    for axis in 0..2 {
        if package.sides[axis] + package.sides[axis + 2] == 0 {
            continue;
        }
        let mut lands = Lands::new(span(package, axis)?, lengths[axis], widths[axis], &goals);
        let exposed = package.exposed.map_or(0., |exposed| exposed.size[axis].usual_mm());
        let least = exposed + 2. * TO_EXPOSED.max(to_mm(limits.clearance));
        if exposed > 0. && lands.gap < least {
            notes.push(format!(
                "Pads {:.2} mm shorter at the heel, to keep off the exposed pad.",
                (least - lands.gap) / 2.
            ));
            lands.gap = least;
        }
        if lands.gap <= 0. || lands.gap >= lands.span {
            return Err("The pads would meet in the middle. Check the span and the length of the leads.".into());
        }
        found[axis] = Some(lands);
    }
    if let [Some(across), Some(along)] = &mut found {
        keep_corners_apart(package, limits, [across, along], notes)?;
    }
    Ok(found.map(|lands| {
        let lands = lands.unwrap_or_default();
        let (length, place) = lands.length_and_place();
        ([length, lands.width], place)
    }))
}

/// Shortens the pads at the heel where the last of one side and the first of the next come too close.
fn keep_corners_apart(
    package: &Package,
    limits: &Limits,
    lands: [&mut Lands; 2],
    notes: &mut Vec<String>,
) -> Result<(), String> {
    const STEP: f64 = 0.01;
    let pitch = package.pitch()?;
    let clearance = to_mm(limits.clearance);
    // How far the outer edge of the last pad of a row is from the middle of it.
    let reach = |axis: usize, width: f64| {
        let count = package.sides[axis].max(package.sides[axis + 2]);
        f64::from(count - 1) / 2. * pitch + width / 2.
    };
    let [across, along] = lands;
    let room = [
        across.gap / 2. - reach(1, along.width),
        along.gap / 2. - reach(0, across.width),
    ];
    // Rounded corners leave more room, as it is their middles that are across from each other.
    let round: f64 = [across.width, along.width]
        .iter()
        .map(|width| (width / 4.).min(0.25))
        .sum();
    let apart = |cut: f64| {
        let [x, y] = room.map(|room| (room + cut + round).max(0.));
        x.hypot(y) - round
    };
    let longest = ((across.span - across.gap).min(along.span - along.gap) / 2. / STEP) as u32;
    let steps = (0..longest).find(|steps| apart(f64::from(*steps) * STEP) >= clearance - 1e-6);
    let Some(steps) = steps else {
        return Err(format!(
            "The pads at the corners can't be {clearance} mm apart. Check the pitch and the leads."
        ));
    };
    if steps > 0 {
        let cut = f64::from(steps) * STEP;
        notes.push(format!(
            "Pads {cut:.2} mm shorter at the heel, for {clearance} mm between those at the corners."
        ));
        across.gap += 2. * cut;
        along.gap += 2. * cut;
    }
    Ok(())
}

/// From tip to tip of the leads.
fn span(package: &Package, axis: usize) -> Result<Range, String> {
    match (package.style, package.span, package.body) {
        (_, Some(span), _) => Ok(span[axis].into()),
        (Style::NoLead, None, Some(body)) => {
            let edge = package.edge.unwrap_or_default();
            Ok(Range::from(body[axis]).without_twice(edge))
        }
        (Style::NoLead, ..) => Err("The size of the body is missing.".into()),
        _ => Err("The span from tip to tip of the leads is missing.".into()),
    }
}

fn goals(package: &Package) -> Result<Goals, String> {
    let table = match package.style {
        Style::FlatLead => Table::FlatLead,
        Style::NoLead if package.edge.is_some_and(|edge| edge.usual > 0) => Table::PulledBack,
        Style::NoLead => Table::NoLead,
        _ if package.pitch()? < FINE => Table::FineGullWing,
        _ => Table::GullWing,
    };
    Ok(table.goals(package.density))
}

/// What the courtyard keeps round body and pads.
pub(in crate::footprint) fn courtyard(package: &Package) -> f64 {
    goals(package).map_or(0.25, |goals| goals.courtyard)
}
