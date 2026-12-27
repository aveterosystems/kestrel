//! Changing the rows, columns and merged cells of a table on a sheet.
//!
//! These give the table as it would be, for [`Setting::Table`](super::Setting::Table).

use std::collections::BTreeSet;
use std::ops::{Range, RangeInclusive};
use std::sync::Arc;

use ecad_model::*;

use super::command::Error;
use super::draft::check_place;
use super::work::Work;
use crate::command::{LETTER_HEIGHTS, NO_SUCH_HEIGHT};
use crate::outline::Grip;

/// How wide a column and how high a row can be.
const SIZES: RangeInclusive<Nm> = MM / 2..=2000 * MM;
/// How many rows or columns there can be.
pub const MOST_ROWS: usize = 200;

/// Rows or columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Along {
    Rows,
    Columns,
}

/// Cells merged into one, by the rows and columns they are in.
#[derive(Clone, Debug, PartialEq)]
struct Block {
    rows: Range<usize>,
    columns: Range<usize>,
}

impl Block {
    fn side(&mut self, along: Along) -> &mut Range<usize> {
        match along {
            Along::Rows => &mut self.rows,
            Along::Columns => &mut self.columns,
        }
    }

    fn meets(&self, other: &Self) -> bool {
        let meet = |a: &Range<usize>, b: &Range<usize>| a.start < b.end && b.start < a.end;
        meet(&self.rows, &other.rows) && meet(&self.columns, &other.columns)
    }

    fn around(&self, other: &Self) -> Self {
        let around = |a: &Range<usize>, b: &Range<usize>| a.start.min(b.start)..a.end.max(b.end);
        Self {
            rows: around(&self.rows, &other.rows),
            columns: around(&self.columns, &other.columns),
        }
    }

    fn is_merged(&self) -> bool {
        self.rows.len() * self.columns.len() > 1
    }
}

/// The rows and columns a cell covers, inside the table.
fn block(table: &Table, cell: usize) -> Block {
    let (row, column) = table.place_of(cell);
    let (across, down) = table.cells[cell].span;
    Block {
        rows: row..(row + down.max(1) as usize).min(table.rows.len()),
        columns: column..(column + across.max(1) as usize).min(table.columns.len()),
    }
}

fn merged_blocks(table: &Table) -> Vec<Block> {
    let open = (0..table.cells.len()).filter(|&n| !table.cells[n].is_covered());
    open.map(|n| block(table, n)).filter(Block::is_merged).collect()
}

/// Gives every cell the span that these blocks ask for.
fn set_blocks(table: &mut Table, blocks: &[Block]) {
    table.cells.iter_mut().for_each(|cell| cell.span = (1, 1));
    let columns = table.columns.len();
    for block in blocks.iter().filter(|block| block.is_merged()) {
        for row in block.rows.clone() {
            for column in block.columns.clone() {
                table.cells[row * columns + column].span = (0, 0);
            }
        }
        table.cells[block.rows.start * columns + block.columns.start].span =
            (block.columns.len() as u32, block.rows.len() as u32);
    }
}

/// A table with another row or column before the one at `at`, or behind the last. It is as large and looks like the one
/// at `like`.
pub fn with_line(table: &Table, along: Along, at: usize, like: usize) -> Table {
    let mut new = table.clone();
    let mut blocks = merged_blocks(table);
    for block in &mut blocks {
        let side = block.side(along);
        side.start += usize::from(side.start >= at);
        side.end += usize::from(side.end > at);
    }
    let empty = |cell: &Cell| Cell {
        text: "".into(),
        src: None,
        ..cell.clone()
    };
    let columns = table.columns.len();
    match along {
        Along::Rows => {
            new.rows.insert(at, table.rows[like]);
            let row: Vec<_> = table.cells[like * columns..][..columns].iter().map(empty).collect();
            new.cells.splice(at * columns..at * columns, row);
        }
        Along::Columns => {
            new.columns.insert(at, table.columns[like]);
            new.cells.clear();
            for row in table.cells.chunks(columns) {
                new.cells.extend_from_slice(&row[..at]);
                new.cells.push(empty(&row[like]));
                new.cells.extend_from_slice(&row[at..]);
            }
        }
    }
    set_blocks(&mut new, &blocks);
    new
}

/// A table without some rows or columns. `None` when none would be left.
pub fn without_lines(table: &Table, along: Along, gone: &BTreeSet<usize>) -> Option<Table> {
    let mut new = table.clone();
    let columns = table.columns.len();
    let mut blocks = merged_blocks(table);
    for block in &mut blocks {
        let first = block.rows.start * columns + block.columns.start;
        let side = block.side(along);
        if let Some(stays) = side.clone().find(|n| !gone.contains(n)) {
            // The text of a merged cell is in its first one, which may go.
            let steps = stays - side.start;
            let now = first + steps * if along == Along::Rows { columns } else { 1 };
            if now != first {
                new.cells[now].text = table.cells[first].text.clone();
                new.cells[now].style = table.cells[first].style.clone();
                new.cells[now].fill = table.cells[first].fill;
            }
        }
        let before = |end: usize| (0..end).filter(|n| !gone.contains(n)).count();
        *side = before(side.start)..before(side.end);
    }
    let mut n = 0;
    new.cells.retain(|_| {
        let (row, column) = (n / columns, n % columns);
        n += 1;
        !gone.contains(if along == Along::Rows { &row } else { &column })
    });
    let sizes = match along {
        Along::Rows => &mut new.rows,
        Along::Columns => &mut new.columns,
    };
    let mut n = 0;
    sizes.retain(|_| {
        n += 1;
        !gone.contains(&(n - 1))
    });
    if sizes.is_empty() {
        return None;
    }
    set_blocks(&mut new, &blocks);
    Some(new)
}

/// A table with so many rows or columns. They come and go at its end.
pub fn with_count(table: &Table, along: Along, count: usize) -> Table {
    let count_of = |table: &Table| match along {
        Along::Rows => table.rows.len(),
        Along::Columns => table.columns.len(),
    };
    let now = count_of(table);
    let mut new = without_lines(table, along, &(count.max(1)..now).collect()).unwrap_or_else(|| table.clone());
    while count_of(&new) < count {
        let last = count_of(&new);
        new = with_line(&new, along, last, last - 1);
    }
    new
}

/// A table with all cells between the outermost of these as one, which says what each of them said.
pub fn merged(table: &Table, cells: &[usize]) -> Table {
    let mut blocks = merged_blocks(table);
    let chosen = cells
        .iter()
        .filter(|&&n| n < table.cells.len())
        .map(|&n| block(table, n));
    let Some(mut all) = chosen.reduce(|all, one| all.around(&one)) else {
        return table.clone();
    };
    // Merged cells that are partly inside go in whole, which may reach others.
    while let Some(n) = blocks.iter().position(|block| block.meets(&all)) {
        all = all.around(&blocks.swap_remove(n));
    }
    let mut new = table.clone();
    let columns = table.columns.len();
    let inside = all
        .rows
        .clone()
        .flat_map(|row| all.columns.clone().map(move |column| row * columns + column));
    let mut said = Vec::new();
    for n in inside {
        let text = std::mem::replace(&mut new.cells[n].text, "".into());
        if !text.is_empty() && !table.cells[n].is_covered() {
            said.push(text);
        }
    }
    new.cells[all.rows.start * columns + all.columns.start].text = said.join("\n").into();
    blocks.push(all);
    set_blocks(&mut new, &blocks);
    new
}

/// A table with the merged ones among these cells apart again.
pub fn unmerged(table: &Table, cells: &[usize]) -> Table {
    let mut blocks = merged_blocks(table);
    let chosen: Vec<_> = cells
        .iter()
        .filter(|&&n| n < table.cells.len())
        .map(|&n| block(table, n))
        .collect();
    blocks.retain(|block| !chosen.iter().any(|one| one.meets(block)));
    let mut new = table.clone();
    set_blocks(&mut new, &blocks);
    new
}

/// The open cells of a table, from the outermost of these cells to each other. A range from one cell to another.
pub fn cells_between(table: &Table, from: usize, to: usize) -> Vec<usize> {
    let all = block(table, from).around(&block(table, to));
    let open = (0..table.cells.len()).filter(|&n| !table.cells[n].is_covered());
    open.filter(|&n| block(table, n).meets(&all)).collect()
}

/// Where the lines behind each column and below each row can be taken to move them: at the edges where columns and rows
/// begin.
pub(super) fn grips(table: &Table) -> Vec<Grip> {
    let columns = (1..=table.columns.len()).map(|n| table.corner(0, n));
    let rows = (1..=table.rows.len()).map(|n| table.corner(n, 0));
    columns.chain(rows).map(Grip::Corner).collect()
}

/// A table with one of its [`grips`] moved to a place, which makes the column or row before it larger or smaller.
pub(super) fn dragged(table: &Table, grip: Point, to: Point) -> Option<Table> {
    // As it lies when it is level.
    let to = (to - table.at).rotated(-table.angle());
    let mut new = table.clone();
    let size = |size: Nm| size.clamp(*SIZES.start(), *SIZES.end());
    if let Some(n) = (1..=table.columns.len()).find(|&n| table.corner(0, n) == grip) {
        let before: Nm = table.columns[..n - 1].iter().sum();
        new.columns[n - 1] = size(to.x - before);
        return Some(new);
    }
    let n = (1..=table.rows.len()).find(|&n| table.corner(n, 0) == grip)?;
    let before: Nm = table.rows[..n - 1].iter().sum();
    new.rows[n - 1] = size(to.y - before);
    Some(new)
}

/// Makes the table with this number what another one is.
pub(super) fn set_table(work: &mut Work, src: u32, table: &Table) -> Result<(), Error> {
    check_table(table)?;
    let mut table = Table {
        src: Some(src),
        ..table.clone()
    };
    work.number_cells(&mut table);
    let old = work.tables.iter_mut().find(|old| old.src == Some(src));
    *old.ok_or(Error::Unfit("That isn't a table."))? = table;
    Ok(())
}

/// Refuses a table that a file can't hold or nobody could read.
pub(super) fn check_table(table: &Table) -> Result<(), Error> {
    let (rows, columns) = (table.rows.len(), table.columns.len());
    if rows == 0 || columns == 0 || rows.max(columns) > MOST_ROWS {
        return Err(Error::Unfit("A table can have 1 to 200 rows and columns."));
    }
    if table.cells.len() != rows * columns {
        return Err(Error::Unfit("Each row needs a cell in every column."));
    }
    if !table.rows.iter().chain(&table.columns).all(|size| SIZES.contains(size)) {
        return Err(Error::Unfit("Rows and columns can be 0.5 mm to 2 m."));
    }
    if !table
        .cells
        .iter()
        .all(|cell| LETTER_HEIGHTS.contains(&cell.style.size.1))
    {
        return Err(Error::Unfit(NO_SUCH_HEIGHT));
    }
    if [table.border, table.separators].iter().any(|line| line.width < 0) {
        return Err(Error::Unfit("A line can't have a negative width."));
    }
    check_place(table.at)?;
    check_place(table.corner(rows, columns))
}

/// A new table of empty cells with all lines, whose first cell begins at zero.
pub fn new_table(rows: usize, columns: usize, (wide, high): (Nm, Nm), style: TextStyle) -> Table {
    let cell = Cell {
        text: Arc::from(""),
        style,
        fill: SchFill::None,
        span: (1, 1),
        src: None,
    };
    Table {
        at: Point::ZERO,
        upright: false,
        columns: vec![wide; columns],
        rows: vec![high; rows],
        cells: vec![cell; rows * columns],
        border: TableLine::default(),
        separators: TableLine::default(),
        shown: TableLines::default(),
        src: None,
    }
}
