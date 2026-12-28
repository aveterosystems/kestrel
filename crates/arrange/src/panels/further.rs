//! A further sheet, for a circuit that is too large for one. It goes on the first sheet, which shows a reader what the
//! others hold.

use std::sync::Arc;

use ecad_edit::schematic::{Command, New, NewSheet, SheetSource};
use ecad_model::*;
use ecad_nets::Page;

use super::found::rooms;
use super::rows::{APART, Room};
use super::{Settling, around, found, frame_shape, settle, spread};
use crate::Error;
use crate::drawing::unfit;
use crate::layout::fit_in;
use crate::squares::{Area, Cell};
use crate::symbols::SIZE;
use crate::writing::{Written, title};

/// The block of the first sheet that the others are in.
const SHEETS: &str = "Sheets";
/// The box of a sheet.
const SIZE_OF_SHEET: Cell = Cell::new(40, 14);
/// Beyond any paper, until it has its place.
const AWAY: Cell = Cell::new(1_600, 600);

/// The commands that add an empty sheet to the first one, and the schematic with it. `file` has to be free.
///
/// Where the first sheet has all its blocks in frames, or nothing at all, it goes into one with a title of its own.
pub fn add_sheet(schematic: &Schematic, name: &str, file: &str) -> Result<(Vec<Command>, Schematic), Error> {
    let Some(page) = Page::new(schematic, 0) else {
        return unfit("There's no sheet to put it on.");
    };
    let sheet = schematic.instances[0].sheet as u32;
    let here = found(&page);
    let mut written = Written::on(schematic);
    let new = |at: Cell| {
        let size = SIZE_OF_SHEET.point();
        Command::AddSheet(Box::new(NewSheet {
            on: sheet,
            at: at.point(),
            size: (size.x, size.y),
            name: name.into(),
            source: SheetSource::New(file.into()),
        }))
    };
    if !here.is_whole() {
        let standing: Vec<Area> = rooms(&page).into_iter().map(|(_, room)| Area::under(room)).collect();
        let room = Room::on(ecad_nets::paper(&page.sheet().title.paper));
        let size = area_of(Cell::default()).size();
        let Some(corners) = fit_in(room.inside, room.title, &standing, &[size], APART) else {
            return Err(Error::NoRoom {
                needed: (size.point().x, size.point().y),
            });
        };
        written.run(new(corners[0] - area_of(Cell::default()).min))?;
        return Ok((written.commands, written.schematic));
    }
    let settling = Settling::of(&here, &page.sheet().title);
    if !here.panels.is_empty() {
        spread(&mut written, sheet, &here)?;
    }
    written.run(new(AWAY))?;
    let more = if here.panels.iter().any(|panel| &*panel.name == SHEETS) {
        vec![(Arc::from(SHEETS), area_of(AWAY))]
    } else {
        let words = title(&SHEETS.into(), Point::ZERO);
        let (frame, at, _) = around(area_of(AWAY), &words, None);
        let new = vec![
            New::Text(SchText { at, ..words }),
            New::Drawing(vec![frame_shape(frame)]),
        ];
        written.run(Command::Add { sheet, new })?;
        Vec::new()
    };
    settle(&mut written, sheet, 0, &settling, &[], &more)?;
    Ok((written.commands, written.schematic))
}

/// The box of a sheet with its name above and its file below.
fn area_of(at: Cell) -> Area {
    let (min, size) = (at.point(), SIZE_OF_SHEET.point());
    Area::under(Rect::around([min, min + size]).grown(2 * SIZE))
}
