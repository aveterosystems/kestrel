//! Where each piece of the drawing goes on the sheet.
//!
//! - `flow`: what feeds what, and with that the order from left to right.
//! - `columns`: things side by side in that order, with their rows in line.
//! - `paper`: what is on the sheet already, and where there is room.

mod columns;
mod flow;
mod paper;

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::{Nm, Rect};
use ecad_nets::Page;

use crate::Error;
use crate::circuit::{Circuit, Reading};
use crate::patch::Patch;
use crate::sections::Sections;
use crate::squares::{Area, Cell, STEP};
use columns::{Wanted, columns};
use paper::{APART, CLOSE, Paper};

pub(crate) use flow::{Link, links};
pub(crate) use paper::{body_rooms, field_rooms, frame, lines, shape_rooms, shapes, solid};

/// Where a patch may go.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Spot {
    /// What it belongs to, and goes as near to as can be.
    pub near: Option<Area>,
    /// The section of the sheet.
    pub section: usize,
    /// The block in a frame on the sheet that it is to be part of.
    pub into: Option<Arc<str>>,
}

/// Patches that want a place on the sheet.
pub(crate) struct Places<'a> {
    pub circuit: &'a Circuit,
    pub patches: &'a [Patch],
    pub spots: &'a [Spot],
    /// What is on the sheet and stays there.
    pub standing: &'a [Area],
    /// Where they have to stay in the sections of the sheet, and what stands there only has to be kept clear of.
    pub sections: Option<&'a Sections>,
}

impl Places<'_> {
    /// How far to move each patch on paper of this size.
    pub fn on(&self, own: (Nm, Nm)) -> Result<Vec<Cell>, Error> {
        let areas: Vec<Area> = self.patches.iter().map(Patch::area).collect();
        let pieces = |patch: &Patch| patch.symbols.iter().map(|s| s.piece).collect();
        let sets: Vec<Vec<usize>> = self.patches.iter().map(pieces).collect();
        let links = links(self.circuit, &sets);
        let ranks = flow::ranks(self.patches.len(), &links);
        let wanted = Wanted::new(&areas, &links, &ranks);
        let mut full = match self.on_paper(&wanted, own) {
            Ok(places) => return Ok(places),
            Err(section) => section,
        };
        let larger = ["A3", "A2", "A1", "A0"].map(ecad_nets::paper);
        let mut larger = larger.into_iter().filter(|size| size.0 > own.0 || size.1 > own.1);
        // The section that has no room on the largest paper either is the one between lines.
        let would_do = larger.find(|&size| self.on_paper(&wanted, size).map_err(|section| full = section).is_ok());
        if would_do.is_none() && self.sections.is_some_and(|sections| sections.count() > 1) {
            return Err(self.too_small(full));
        }
        let needed = would_do.unwrap_or_else(|| {
            let rooms = areas
                .iter()
                .map(|a| Nm::from((a.size().x + APART) * (a.size().y + APART)));
            let side = (rooms.sum::<Nm>() as f64 * 1.5).sqrt() * STEP as f64;
            ((side * 2f64.sqrt()) as Nm, side as Nm)
        });
        Err(Error::NoRoom { needed })
    }

    /// The places on paper of this size, or the section that has no room.
    fn on_paper(&self, wanted: &Wanted, size: (Nm, Nm)) -> Result<Vec<Cell>, usize> {
        let mut places = vec![Cell::default(); self.patches.len()];
        let sections: BTreeSet<usize> = self.spots.iter().map(|spot| spot.section).collect();
        for section in sections {
            let apart = if self.sections.is_some() {
                &[APART, CLOSE][..]
            } else {
                &[APART]
            };
            let paper = self.paper(section, size);
            let found = apart
                .iter()
                .find_map(|&apart| self.in_section(section, wanted, &paper.apart(apart)));
            for (n, place) in found.ok_or(section)? {
                places[n] = place;
            }
        }
        Ok(places)
    }

    fn paper(&self, section: usize, size: (Nm, Nm)) -> Paper {
        let (inside, title) = frame(size);
        match self.sections {
            Some(sections) => {
                let region = sections.region(section, size);
                Paper::new(
                    region.inside,
                    self.standing,
                    region.outside.into_iter().chain([title]),
                    false,
                )
            }
            None => Paper::new(inside, self.standing, [title], true),
        }
    }

    /// First those that belong near something, and then the others.
    fn in_section(&self, section: usize, wanted: &Wanted, paper: &Paper) -> Option<Vec<(usize, Cell)>> {
        let mut paper = paper.clone();
        let mut places = Vec::new();
        let here = |n: &usize| self.spots[*n].section == section;
        for n in (0..self.spots.len()).filter(here) {
            let Some(there) = self.spots[n].near else { continue };
            let place = paper.nearest(&there, wanted.areas[n])?;
            paper.add(wanted.areas[n].moved(place));
            places.push((n, place));
        }
        let others = wanted.of(|n| here(&n) && self.spots[n].near.is_none());
        let found = on_paper(&others, &paper)?;
        places.extend(others.order.iter().map(|&n| (n, found[n])));
        Some(places)
    }

    /// Says which section has no room for its parts.
    fn too_small(&self, section: usize) -> Error {
        let here = std::iter::zip(self.patches, self.spots).filter(|(_, spot)| spot.section == section);
        let parts = here.flat_map(|(patch, _)| &patch.symbols);
        let parts = parts
            .map(|s| &self.circuit.pieces[s.piece])
            .filter(|piece| !piece.is_sign());
        let first = parts.map(|piece| &*piece.reference).min().unwrap_or("some parts");
        Error::Hemmed(first.into())
    }
}

/// Corners for things of some sizes on paper with others that stay, beside and below those, and `apart` from each other.
pub(crate) fn fit_in(inside: Area, title: Area, standing: &[Area], sizes: &[Cell], apart: i32) -> Option<Vec<Cell>> {
    let whole = |&size: &Cell| Area {
        min: Cell::default(),
        max: size - Cell::new(1, 1),
    };
    let areas: Vec<Area> = sizes.iter().map(whole).collect();
    let paper = Paper::new(inside, standing, [title], true).apart(apart);
    paper.first_fit(&areas, &(0..sizes.len()).collect::<Vec<_>>())
}

/// The room that everything on a sheet takes, but what is drawn again. Lines and boxes are left to the sections where
/// parts stay in those.
pub(crate) fn standing(page: &Page, reading: &Reading) -> Vec<Area> {
    let wires = page.sheet().wires.iter().map(|w| Rect::around([w.start, w.end]));
    let shapes = shapes(page).into_iter().filter(|_| reading.sections.is_none());
    let all = solid(page, reading).into_iter().chain(wires).chain(shapes);
    all.map(Area::under).collect()
}

/// In columns on the empty paper, or else beside or below what is there, or else wherever there is room.
fn on_paper(wanted: &Wanted, paper: &Paper) -> Option<Vec<Cell>> {
    if wanted.order.is_empty() {
        return Some(vec![Cell::default(); wanted.areas.len()]);
    }
    let inside = paper.inside;
    let regions = match paper.standing {
        None => paper.corners().into_iter().map(|min| Area { min, ..inside }).collect(),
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
