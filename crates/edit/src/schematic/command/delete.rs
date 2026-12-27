//! Taking things away.
//!
//! What becomes of dots, fields and the pins of sheets is ported from KiCad's
//! `eeschema/tools/sch_edit_tool.cpp`. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::HashSet;

use ecad_model::*;
use ecad_nets::Item;

use super::Error;
use super::arrange::each;
use crate::schematic::contacts;
use crate::schematic::draft::Draft;
use crate::schematic::item::{Picked, SheetItem};
use crate::schematic::wiring::{clean, remove_dots, take_stretch_out};
use crate::schematic::work::Work;

pub(super) fn delete(draft: &mut Draft, items: &[SheetItem]) -> Result<(), Error> {
    let mut lost_sheets = false;
    each(draft, items, |work, free| {
        let picked = Picked::with_cells(work, free)?;
        lost_sheets |= work.children.iter().any(|c| picked.has(c.src));
        remove(work, &picked);
        Ok(())
    })?;
    if lost_sheets {
        draft.uses_change();
    }
    Ok(())
}

pub(super) fn break_wire(draft: &mut Draft, wire: SheetItem, from: Point, to: Point) -> Result<(), Error> {
    let Item::Wire(n) = wire.item else {
        return Err(Error::NoItem(wire));
    };
    each(draft, &[wire], |work, _| {
        match take_stretch_out(work, n as usize, from, to) {
            true => Ok(()),
            false => Err(Error::Unfit("That isn't on the wire.")),
        }
    })
}

fn remove(work: &mut Work, picked: &Picked) {
    hide_fields(work, picked);
    let left = Picked {
        cells: picked.cells.clone(),
        ..Picked::default()
    };
    left.cells_in(&mut work.tables).for_each(|cell| cell.text = "".into());
    let on_picked = |c: &contacts::Contact| {
        picked.whole.contains(&c.src) || c.pin.is_some_and(|pin| picked.pins.contains(&(c.src, pin)))
    };
    let places: Vec<Point> = contacts::all(work)
        .into_iter()
        .filter(on_picked)
        .map(|c| c.at)
        .collect();
    for child in &mut work.children {
        let mut n = 0;
        child.pins.retain(|_| {
            n += 1;
            !child.src.is_some_and(|src| picked.pins.contains(&(src, n - 1)))
        });
    }
    let dots = work.junctions.iter().filter(|j| picked.has(j.src));
    let (dots, dot_srcs): (Vec<Point>, HashSet<u32>) = dots.filter_map(|j| Some((j.at, j.src?))).unzip();
    let rest: HashSet<u32> = picked.whole.difference(&dot_srcs).copied().collect();
    work.remove(&rest);
    remove_dots(work, &dots);
    clean(work, places.into_iter().filter(|p| !dots.contains(p)));
}

fn hide_fields(work: &mut Work, picked: &Picked) {
    for &(symbol, n) in &picked.fields {
        let symbol = work.symbols.iter_mut().find(|s| s.src == Some(symbol));
        if let Some(field) = symbol.and_then(|s| s.properties.get_mut(n)) {
            field.text.visible = false;
        }
    }
}
