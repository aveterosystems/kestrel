//! Where each piece of the drawing goes on the sheet.
//!
//! - `flow`: what feeds what, and with that the order from left to right.
//! - `columns`: things side by side in that order, with their rows in line.
//! - `paper`: what is on the sheet already, and where there is room.

mod columns;
mod flow;
mod paper;

use ecad_model::{Nm, Rect};
use ecad_nets::Page;

use crate::circuit::Circuit;
use crate::patch::Patch;
use crate::squares::{Area, Cell, STEP};
use columns::{Wanted, columns};
use paper::{APART, Paper};

pub(crate) use paper::{body_rooms, field_rooms, frame, solid};

/// How far to move each patch so that it stands in its place on the sheet, beside what is `standing` there, and as
/// `near` as can be to what it belongs to. If there is no room, the size of paper that would do.
pub(crate) fn places(
    circuit: &Circuit,
    patches: &[Patch],
    near: &[Option<Area>],
    page: &Page,
    standing: &[Area],
) -> Result<Vec<Cell>, (Nm, Nm)> {
    let areas: Vec<Area> = patches.iter().map(Patch::area).collect();
    let links = flow::links(circuit, patches);
    let ranks = flow::ranks(patches.len(), &links);
    let mut wanted = Wanted::new(&areas, &links, &ranks);
    wanted.order.retain(|&n| near[n].is_none());
    let on = |size: (Nm, Nm)| {
        let mut standing = standing.to_vec();
        let mut places = vec![Cell::default(); areas.len()];
        for (n, area) in near.iter().enumerate().filter_map(|(n, area)| Some((n, (*area)?))) {
            places[n] = Paper::new(size, &standing).nearest(&area, areas[n])?;
            standing.push(areas[n].moved(places[n]));
        }
        let others = on_paper(&wanted, &Paper::new(size, &standing))?;
        wanted.order.iter().for_each(|&n| places[n] = others[n]);
        Some(places)
    };
    let own = ecad_nets::paper(&page.sheet().title.paper);
    if let Some(places) = on(own) {
        return Ok(places);
    }
    let larger = ["A3", "A2", "A1", "A0"].map(ecad_nets::paper);
    let mut larger = larger.into_iter().filter(|size| size.0 > own.0 || size.1 > own.1);
    let would_do = larger.find(|&size| on(size).is_some());
    Err(would_do.unwrap_or_else(|| {
        let rooms = areas
            .iter()
            .map(|a| Nm::from((a.size().x + APART) * (a.size().y + APART)));
        let side = (rooms.sum::<Nm>() as f64 * 1.5).sqrt() * STEP as f64;
        ((side * 2f64.sqrt()) as Nm, side as Nm)
    }))
}

/// The room that everything on a sheet takes, but the symbols in `without`.
pub(crate) fn standing(page: &Page, without: &[usize]) -> Vec<Area> {
    let wires = page.sheet().wires.iter().map(|w| Rect::around([w.start, w.end]));
    solid(page, without).into_iter().chain(wires).map(Area::under).collect()
}

/// In columns on the empty paper, or else beside or below what is there, or else wherever there is room.
fn on_paper(wanted: &Wanted, paper: &Paper) -> Option<Vec<Cell>> {
    if wanted.order.is_empty() {
        return Some(vec![Cell::default(); wanted.areas.len()]);
    }
    let inside = paper.inside;
    let regions = match paper.standing {
        None => vec![inside],
        Some(there) => {
            let (right, below) = (there.max.x + APART + 1, there.max.y + APART + 1);
            let beside = Cell::new(right.max(inside.min.x), inside.min.y);
            // In line with what is above, if that leaves enough room.
            let in_line = Cell::new(there.min.x.max(inside.min.x), below.max(inside.min.y));
            let below = Cell::new(inside.min.x, in_line.y);
            [beside, in_line, below].map(|min| Area { min, ..inside }).to_vec()
        }
    };
    let found = regions.iter().find_map(|region| columns(wanted, paper, *region));
    found
        .or_else(|| paper.first_fit(wanted.areas, &wanted.order))
        .or_else(|| {
            let mut by_height = wanted.order.clone();
            by_height.sort_by_key(|&n| std::cmp::Reverse(wanted.areas[n].size().y));
            paper.first_fit(wanted.areas, &by_height)
        })
}
