//! Where all panels of a sheet go in the end, once everything is drawn in them, and on which paper.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ecad_edit::PageSetting;
use ecad_edit::schematic::{Command, New, Setting, SheetItem};
use ecad_model::*;
use ecad_nets::{Item, Nets, Page, Paper};

use super::put::{put, put_with};
use super::reading::Wanted;
use super::rows::{APART, Room};
use super::search::best;
use super::{Found, Panel, found, note, note_place};
use crate::Error;
use crate::circuit::{Circuit, Origin, on_page};
use crate::layout::{Link, fit_in, links};
use crate::squares::{Area, Cell};
use crate::writing::Written;

/// The papers after the one that a sheet has. IEC 61082-1 takes the sizes of ISO 216.
const LARGER: [&str; 5] = ["A4", "A3", "A2", "A1", "A0"];
/// The same for a sheet of the United States (ASME Y14.1).
const LARGER_US: [&str; 4] = ["USLedger", "C", "D", "E"];

/// The sheet before anything was drawn on it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Settling {
    /// The frames of its panels, by their names.
    pub was: BTreeMap<Arc<str>, Area>,
    /// Its paper, as its file has it.
    pub paper: Arc<str>,
}

impl Settling {
    pub fn of(found: &Found, title: &Title) -> Self {
        Self {
            was: found
                .panels
                .iter()
                .map(|panel| (panel.name.clone(), panel.area))
                .collect(),
            paper: title.paper.clone(),
        }
    }

    /// The same for a sheet of which every part is drawn again, so that nothing has a place.
    pub fn anew(title: &Title) -> Self {
        Self {
            paper: title.paper.clone(),
            ..Self::default()
        }
    }

    /// Whether every panel stands where we would put one: at the edge of the paper or right after another one.
    /// Otherwise somebody has chosen the places.
    fn is_ours(&self) -> bool {
        let first = crate::layout::frame(ecad_nets::paper(&self.paper)).0.min;
        let after = |edge: i32, start: i32, end: fn(&Area) -> i32| {
            edge == start || self.was.values().any(|other| end(other) + APART + 1 == edge)
        };
        let mut all = self.was.values();
        all.all(|area| after(area.min.x, first.x, |a| a.max.x) && after(area.min.y, first.y, |a| a.max.y))
    }
}

/// Gives all panels of a sheet their places, and the sheet the smallest paper from its own on that has room for them.
/// `notes` are new notes by the names of their blocks, and `more` is what goes into blocks that were there, still outside
/// of their frames.
pub(crate) fn settle(
    written: &mut Written,
    sheet: u32,
    instance: usize,
    before: &Settling,
    notes: &[(Arc<str>, Arc<str>)],
    more: &[(Arc<str>, Area)],
) -> Result<(), Error> {
    for (name, area) in more {
        let schematic = written.schematic.clone();
        let page = Page {
            schematic: &schematic,
            instance,
            nets: None,
        };
        if let Some(panel) = found(&page).panels.iter().find(|panel| panel.name == *name) {
            put_with(written, sheet, panel, *area)?;
        }
    }
    write_notes(written, sheet, instance, notes)?;
    let schematic = written.schematic.clone();
    let page = Page {
        schematic: &schematic,
        instance,
        nets: None,
    };
    let found = found(&page);
    if !found.is_whole() {
        return crate::drawing::unfit("Something is outside the frames of the blocks.");
    }
    let wanted = wanted(&page, &found.panels, before);
    let own = ecad_nets::paper(&before.paper);
    let is_us = before.paper.starts_with("US") || before.paper.split(' ').next().is_some_and(|name| name.len() == 1);
    let sizes = if is_us { &LARGER_US[..] } else { &LARGER[..] };
    let larger = sizes.iter().copied().filter(|name| {
        let size = ecad_nets::paper(name);
        size != own && size.0 >= own.0 && size.1 >= own.1
    });
    let is_ours = before.is_ours();
    let place = |paper: &str| {
        let room = Room::on(ecad_nets::paper(paper));
        let frames = if is_ours {
            best(&wanted, &room)
        } else {
            kept(&wanted, &room)
        };
        frames.map(|frames| (paper.to_owned(), frames))
    };
    let Some((paper, frames)) = [&*before.paper].into_iter().chain(larger).find_map(place) else {
        return Err(Error::NoRoom {
            needed: needed(&wanted),
        });
    };
    put(written, sheet, &found.panels, &frames)?;
    if *written.schematic.sheets[sheet as usize].title.paper != *paper {
        written.run(Command::Page {
            sheets: vec![sheet],
            to: PageSetting::Paper(Paper::read(&paper)),
        })?;
    }
    Ok(())
}

/// About the size of a sheet for so much.
fn needed(wanted: &Wanted) -> (Nm, Nm) {
    let all: f64 = wanted
        .least
        .iter()
        .map(|size| f64::from(size.x) * f64::from(size.y))
        .sum();
    let high = (all * 1.5 / 2f64.sqrt()).sqrt() * crate::squares::STEP as f64;
    ((high * 2f64.sqrt()) as Nm, high as Nm)
}

/// Puts notes in the place of those that a block has. An empty one only takes those away.
fn write_notes(
    written: &mut Written,
    sheet: u32,
    instance: usize,
    notes: &[(Arc<str>, Arc<str>)],
) -> Result<(), Error> {
    for (name, text) in notes {
        let page = Page {
            schematic: &written.schematic,
            instance,
            nets: None,
        };
        let found = found(&page);
        let Some(panel) = found.panels.iter().find(|panel| panel.name == *name) else {
            return crate::drawing::unfit(format!("There's no block called “{name}” on this sheet."));
        };
        let new = note(text, panel.content.size().x);
        let old = panel.note.map(|n| SheetItem {
            sheet,
            item: Item::Text(n as u32),
        });
        let command = match old {
            Some(item) if new.text.is_empty() => Command::Delete { items: vec![item] },
            Some(item) => Command::Set {
                items: vec![item],
                to: Setting::Text(new.text),
            },
            None if new.text.is_empty() => continue,
            None => Command::Add {
                sheet,
                new: vec![New::Text(SchText {
                    at: note_place(panel.area),
                    ..new
                })],
            },
        };
        written.run(command)?;
    }
    Ok(())
}

fn wanted(page: &Page, panels: &[Panel], before: &Settling) -> Wanted {
    let nets = Nets::build(page.schematic);
    let circuit = on_page(page, &nets);
    let members: Vec<Vec<usize>> = panels.iter().map(|panel| members(&circuit, panel)).collect();
    let of_panel = |n: usize| {
        let ids = members[n]
            .iter()
            .map(|&piece| (&circuit.pieces[piece].id, circuit.pieces[piece].unit));
        let mut ids: Vec<_> = ids.collect();
        ids.sort();
        ids
    };
    let alike = (0..panels.len()).map(|n| (0..n).find(|&other| of_panel(other) == of_panel(n)).unwrap_or(n));
    let alike: Vec<usize> = alike.collect();
    // Blocks that are alike get frames of one size.
    let least = |n: usize| {
        let twins = (0..panels.len())
            .filter(|&other| alike[other] == alike[n])
            .map(|other| panels[other].least());
        twins.fold(Cell::default(), |most, size| {
            Cell::new(most.x.max(size.x), most.y.max(size.y))
        })
    };
    Wanted {
        least: (0..panels.len()).map(least).collect(),
        links: shared(links(&circuit, &members)),
        is_input: members
            .iter()
            .map(|pieces| pieces.iter().any(|piece| circuit.origins.inputs.contains(piece)))
            .collect(),
        was: panels
            .iter()
            .map(|panel| before.was.get(&panel.name).copied())
            .collect(),
        alike,
    }
}

/// What a supply that feeds many blocks says of each is less, down to what a signal says.
fn shared(mut links: Vec<Link>) -> Vec<Link> {
    let is_supply = |link: &Link| link.weight > 1.0;
    let fed = |from: usize| links.iter().filter(|link| link.from == from && is_supply(link)).count();
    let counts: Vec<usize> = links.iter().map(|link| fed(link.from)).collect();
    for (link, fed) in std::iter::zip(&mut links, counts) {
        if is_supply(link) {
            link.weight = (link.weight / fed as f64).max(1.0);
        }
    }
    links
}

/// The parts of a panel, without KiCad's own signs.
fn members(circuit: &Circuit, panel: &Panel) -> Vec<usize> {
    let symbols: BTreeSet<u32> = panel
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Symbol(n) => Some(*n),
            _ => None,
        })
        .collect();
    let pieces = circuit.pieces.iter().enumerate().filter(|(_, piece)| !piece.is_sign());
    let here = pieces.filter(|(_, piece)| matches!(piece.origin, Origin::Again(n) if symbols.contains(&(n as u32))));
    here.map(|(n, _)| n).collect()
}

/// Leaves what somebody placed where it is, as far as that has room, and puts the others where there is some.
fn kept(wanted: &Wanted, room: &Room) -> Option<Vec<Area>> {
    let grown = |n: usize| {
        let was = wanted.was[n]?;
        let (now, least) = (was.size(), wanted.least[n]);
        let size = Cell::new(now.x.max(least.x), now.y.max(least.y));
        Some(Area {
            min: was.min,
            max: was.min + size - Cell::new(1, 1),
        })
    };
    let mut frames: Vec<Option<Area>> = vec![None; wanted.least.len()];
    let has_grown = |n: usize| grown(n) != wanted.was[n];
    let mut order: Vec<usize> = (0..frames.len()).collect();
    order.sort_by_key(|&n| has_grown(n));
    for &n in &order {
        let is_free = |frame: &Area| !frames.iter().flatten().any(|other| other.meets(frame));
        frames[n] = grown(n).filter(|frame| !has_grown(n) || is_free(frame) && room.inside.holds(frame));
    }
    let standing: Vec<Area> = frames.iter().flatten().copied().collect();
    let left: Vec<usize> = (0..frames.len()).filter(|&n| frames[n].is_none()).collect();
    let sizes: Vec<Cell> = left.iter().map(|&n| wanted.least[n]).collect();
    let corners = fit_in(room.inside, room.title, &standing, &sizes, APART)?;
    for (n, min) in std::iter::zip(left, corners) {
        frames[n] = Some(Area {
            min,
            max: min + wanted.least[n] - Cell::new(1, 1),
        });
    }
    frames.into_iter().collect()
}
