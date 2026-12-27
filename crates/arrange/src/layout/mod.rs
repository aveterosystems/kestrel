//! Where each piece of the drawing goes on the sheet.
//!
//! - `flow`: what feeds what, and with that the order from left to right.
//! - `columns`: things side by side in that order, with their rows in line.
//! - `paper`: what is on the sheet already, and where there is room.

mod columns;
mod flow;
mod paper;

use ecad_model::Nm;
use ecad_nets::Page;

use crate::circuit::Circuit;
use crate::patch::Patch;
use crate::squares::{Area, Cell, STEP};
use columns::{Wanted, columns};
use paper::{APART, Paper, standing};

pub(crate) use paper::{body_rooms, field_rooms};

/// How far to move each patch so that it stands in its place on the sheet, beside all that is there but the symbols
/// in `without`. If there is no room, the size of paper that would do.
pub(crate) fn places(
    circuit: &Circuit,
    patches: &[Patch],
    page: &Page,
    without: &[usize],
) -> Result<Vec<Cell>, (Nm, Nm)> {
    let areas: Vec<Area> = patches.iter().map(Patch::area).collect();
    let links = flow::links(circuit, patches);
    let ranks = flow::ranks(patches.len(), &links);
    let wanted = Wanted::new(&areas, &links, &ranks);
    let standing: Vec<Area> = standing(page, without).into_iter().map(Area::under).collect();
    let own = ecad_nets::paper(&page.sheet().title.paper);
    if let Some(places) = on_paper(&wanted, &Paper::new(own, &standing)) {
        return Ok(places);
    }
    let larger = ["A3", "A2", "A1", "A0"].map(ecad_nets::paper);
    let mut larger = larger.into_iter().filter(|size| size.0 > own.0 || size.1 > own.1);
    let would_do = larger.find(|&size| on_paper(&wanted, &Paper::new(size, &standing)).is_some());
    Err(would_do.unwrap_or_else(|| {
        let rooms = areas
            .iter()
            .map(|a| Nm::from((a.size().x + APART) * (a.size().y + APART)));
        let side = (rooms.sum::<Nm>() as f64 * 1.5).sqrt() * STEP as f64;
        ((side * 2f64.sqrt()) as Nm, side as Nm)
    }))
}

/// In columns on the empty paper, or else beside or below what is there, or else wherever there is room.
fn on_paper(wanted: &Wanted, paper: &Paper) -> Option<Vec<Cell>> {
    let inside = paper.inside;
    let regions = match paper.standing {
        None => vec![inside],
        Some(there) => {
            let (right, below) = (there.max.x + APART + 1, there.max.y + APART + 1);
            let beside = Cell::new(right.max(inside.min.x), inside.min.y);
            let below = Cell::new(inside.min.x, below.max(inside.min.y));
            [beside, below].map(|min| Area { min, ..inside }).to_vec()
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
