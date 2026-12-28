//! Room around each panel, for what is to be added to it.

use ecad_edit::PageSetting;
use ecad_edit::schematic::Command;
use ecad_model::*;
use ecad_nets::Paper;

use super::put::put;
use super::{Found, Panel};
use crate::Error;
use crate::layout::frame;
use crate::squares::{Area, Cell, STEP};
use crate::writing::Written;

/// The room on each side of what a panel holds, about 15 mm. A wire that needs to go further had better be a name.
const ROOM: i32 = 12;
/// Between two frames.
const APART: i32 = 2;

/// Sets the panels of a sheet apart, each in a frame that is much too large, on paper of a size to match.
pub(crate) fn spread(written: &mut Written, sheet: u32, found: &Found) -> Result<(), Error> {
    let sizes: Vec<Cell> = found.panels.iter().map(roomy).collect();
    let all: f64 = sizes.iter().map(|size| f64::from(size.x) * f64::from(size.y)).sum();
    let widest = sizes.iter().map(|size| size.x).max().unwrap_or(0);
    let wide = widest.max((all * 1.5).sqrt() as i32);
    let start = frame((0, 0)).0.min;
    let (mut corner, mut high, mut right) = (start, 0, 0);
    let mut frames = Vec::new();
    for size in sizes {
        if corner.x > start.x && corner.x + size.x > start.x + wide {
            corner = Cell::new(start.x, corner.y + high + APART);
            high = 0;
        }
        frames.push(Area {
            min: corner,
            max: corner + size - Cell::new(1, 1),
        });
        corner.x += size.x + APART;
        right = right.max(corner.x);
        high = high.max(size.y);
    }
    put(written, sheet, &found.panels, &frames)?;
    // The title block has to stay clear of them too.
    let margin = Cell::new(2 * start.x, 5 * start.y);
    let end = Cell::new(right, corner.y + high) + margin;
    let side = |cells: i32| (Nm::from(cells) * STEP).clamp(300 * MM, 3_000 * MM);
    let paper = Paper::Custom {
        width: side(end.x),
        height: side(end.y),
    };
    written.run(Command::Page {
        sheets: vec![sheet],
        to: PageSetting::Paper(paper),
    })
}

fn roomy(panel: &Panel) -> Cell {
    panel.least() + Cell::new(2 * ROOM, 2 * ROOM)
}
