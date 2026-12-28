//! Moving panels, each with all that is in it.

use ecad_edit::schematic::{Command, Setting, SheetItem, Wires};
use ecad_model::*;
use ecad_nets::Item;

use super::{FOOT, HEAD, Panel, SIDE, note_place, shape, title_place};
use crate::Error;
use crate::squares::{Area, Cell};
use crate::writing::Written;

/// Beyond any paper, where panels wait while others take their places.
const AWAY: Point = Point::new(4_000 * MM, 0);

/// Gives each panel another frame, with what it holds in the middle of that. They all leave their places before any of
/// them comes to a new one, so nothing ever touches something of another panel.
pub(super) fn put(written: &mut Written, sheet: u32, panels: &[Panel], frames: &[Area]) -> Result<(), Error> {
    let moves = std::iter::zip(panels, frames);
    let moves = moves.map(|(panel, &frame)| Moving::new(sheet, panel, frame, middle(panel, frame)));
    carry_out(written, moves.collect())
}

/// Moves what a panel holds beside or below something else, whichever makes the better shape, and its frame around both.
pub(super) fn put_with(written: &mut Written, sheet: u32, panel: &Panel, other: Area) -> Result<(), Error> {
    const APART: i32 = 4;
    let (own, size) = (panel.content.size(), other.size());
    let (beside, below) = (own.x + APART + size.x, own.y + APART + size.y);
    let is_beside = beside.max(own.y.max(size.y) * 3 / 2) <= own.x.max(size.x).max(below * 3 / 2);
    let by = if is_beside {
        Cell::new(own.x + APART, 0)
    } else {
        Cell::new(0, own.y + APART)
    };
    let corner = other.min - by;
    let whole = panel.content.moved(corner - panel.content.min).union(other);
    let min = whole.min - Cell::new(SIDE, HEAD);
    let frame = Area {
        min,
        max: min + super::least(whole.size(), panel.title_wide, panel.note_size) - Cell::new(1, 1),
    };
    carry_out(written, vec![Moving::new(sheet, panel, frame, corner)])
}

fn carry_out(written: &mut Written, mut moves: Vec<Moving>) -> Result<(), Error> {
    moves.retain(|one| !one.is_there());
    if moves.is_empty() {
        return Ok(());
    }
    let all = moves
        .iter()
        .flat_map(|one| one.parts.iter().flat_map(|part| part.0.iter().copied()))
        .collect();
    run(written, &mut moves, away(all))?;
    for n in 0..moves.len() {
        for part in 0..moves[n].parts.len() {
            let (items, by) = moves[n].parts[part].clone();
            let back = Command::Move {
                items,
                by: by - AWAY,
                wires: Wires::Leave,
            };
            run(written, &mut moves, back)?;
        }
        let frame = Command::Set {
            items: vec![moves[n].frame],
            to: Setting::Shape(vec![shape(moves[n].to)]),
        };
        run(written, &mut moves, frame)?;
    }
    Ok(())
}

fn away(items: Vec<SheetItem>) -> Command {
    Command::Move {
        items,
        by: AWAY,
        wires: Wires::Leave,
    }
}

/// Runs a command, and finds everything that is still to be moved where it is now.
fn run(written: &mut Written, moves: &mut [Moving], command: Command) -> Result<(), Error> {
    written.run(command)?;
    let Some(outcome) = written.outcomes.last() else {
        return Ok(());
    };
    for one in moves {
        for (items, _) in &mut one.parts {
            *items = items.iter().filter_map(|&item| outcome.change.follow(item)).collect();
        }
        one.frame = outcome.change.follow(one.frame).unwrap_or(one.frame);
    }
    Ok(())
}

/// A panel on its way.
struct Moving {
    frame: SheetItem,
    from: Area,
    to: Area,
    /// What moves together, and how far: what is in the frame, the title and the notes.
    parts: Vec<(Vec<SheetItem>, Point)>,
}

impl Moving {
    /// `corner` is where the upper left corner of what it holds goes.
    fn new(sheet: u32, panel: &Panel, to: Area, corner: Cell) -> Self {
        let on_sheet = |item: Item| SheetItem { sheet, item };
        let text = |n: usize| vec![on_sheet(Item::Text(n as u32))];
        let content = panel.items.iter().map(|&item| on_sheet(item)).collect();
        let mut parts = vec![
            (content, (corner - panel.content.min).point()),
            (text(panel.title), title_place(to) - title_place(panel.area)),
        ];
        let note = panel.note.map(|n| (text(n), note_place(to) - note_place(panel.area)));
        parts.extend(note);
        parts.retain(|part| !part.0.is_empty());
        Self {
            frame: on_sheet(Item::Shape(panel.frame as u32)),
            from: panel.area,
            to,
            parts,
        }
    }

    fn is_there(&self) -> bool {
        self.from == self.to && self.parts.iter().all(|part| part.1 == Point::ZERO)
    }
}

/// Where the upper left corner of what a panel holds goes, for that to be in the middle of a frame.
fn middle(panel: &Panel, frame: Area) -> Cell {
    let note = if panel.note.is_some() { panel.note_size.y + 1 } else { 0 };
    let room = Area {
        min: frame.min + Cell::new(SIDE, HEAD),
        max: frame.max - Cell::new(SIDE, FOOT + note),
    };
    let spare = room.size() - panel.content.size();
    room.min + Cell::new(spare.x.max(0) / 2, spare.y.max(0) / 2)
}
