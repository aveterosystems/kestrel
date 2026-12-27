//! A table on a sheet.
//!
//! Where its cells stand and which lines are drawn is ported from KiCad's `eeschema/sch_table.cpp` and
//! `pcbnew/pcb_table.cpp`. Copyright (C) 2011 Wayne Stambaugh. Copyright (C) 2020 CERN. Copyright The KiCad Developers,
//! see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::sync::Arc;

use crate::{LineStyle, Nm, Point, Rect, SchFill, SchShape, SchText, ShapeKind, Source, TextStyle};

/// Rows of cells with texts, and the lines between and round them.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// Where its first cell begins: the top left corner, or the bottom left one of a table that stands upright.
    pub at: Point,
    /// Turned a quarter anticlockwise, so that rows go up the page.
    pub upright: bool,
    /// The widths of the columns.
    pub columns: Vec<Nm>,
    /// The heights of the rows.
    pub rows: Vec<Nm>,
    /// All of them, row by row. Those that a merged cell covers are there too.
    pub cells: Vec<Cell>,
    /// The line round the table and the one below its first row.
    pub border: TableLine,
    /// The lines between cells.
    pub separators: TableLine,
    pub shown: TableLines,
    pub src: Source,
}

/// A cell of a table.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub text: Arc<str>,
    pub style: TextStyle,
    pub fill: SchFill,
    /// How many columns and rows it covers. Both are 0 in one that another covers.
    pub span: (u32, u32),
    /// Its own number in the file that its table is from.
    pub src: Source,
}

/// How a line of a table is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableLine {
    /// Zero takes the usual width.
    pub width: Nm,
    pub style: LineStyle,
    pub colour: Option<[u8; 4]>,
}

/// Which lines of a table are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableLines {
    pub outside: bool,
    /// Round the cells of the first row.
    pub header: bool,
    pub rows: bool,
    pub columns: bool,
}

impl Default for TableLines {
    fn default() -> Self {
        Self {
            outside: true,
            header: true,
            rows: true,
            columns: true,
        }
    }
}

impl Cell {
    /// Whether a merged cell lies over it.
    pub fn is_covered(&self) -> bool {
        self.span.0 == 0 || self.span.1 == 0
    }
}

impl Table {
    /// The row and the column of a cell.
    pub fn place_of(&self, cell: usize) -> (usize, usize) {
        let columns = self.columns.len().max(1);
        (cell / columns, cell % columns)
    }

    /// Where the row and the column of these numbers begin. One past the last is where the last ends.
    pub fn corner(&self, row: usize, column: usize) -> Point {
        let along = |sizes: &[Nm], n: usize| sizes[..n.min(sizes.len())].iter().sum();
        let from = Point::new(along(&self.columns, column), along(&self.rows, row));
        self.at + from.rotated(self.angle())
    }

    /// The angle of its texts, in degrees.
    pub fn angle(&self) -> f64 {
        if self.upright { 90.0 } else { 0.0 }
    }

    /// The corners of a cell from its first one and clockwise, seen as the table lies.
    fn corners(&self, cell: usize) -> [Point; 4] {
        let (row, column) = self.place_of(cell);
        let (across, down) = self.cells.get(cell).map_or((1, 1), |cell| cell.span);
        let (below, after) = (row + down.max(1) as usize, column + across.max(1) as usize);
        [(row, column), (row, after), (below, after), (below, column)].map(|(row, column)| self.corner(row, column))
    }

    /// What a cell covers, with all that is merged into it.
    pub fn cell_area(&self, cell: usize) -> Rect {
        Rect::around(self.corners(cell))
    }

    /// What the table covers.
    pub fn area(&self) -> Rect {
        Rect::around([self.at, self.corner(self.rows.len(), self.columns.len())])
    }

    /// The cell at a place.
    pub fn cell_at(&self, at: Point) -> Option<usize> {
        let open = |&n: &usize| !self.cells[n].is_covered() && self.cell_area(n).contains(at);
        (0..self.cells.len()).find(open)
    }

    /// The fills of the cells, and after them the lines.
    pub fn shapes(&self) -> Vec<SchShape> {
        let open = (0..self.cells.len()).filter(|&n| !self.cells[n].is_covered());
        let filled = open.filter(|&n| self.cells[n].fill != SchFill::None);
        let fills = filled.map(|n| {
            let Rect { min: a, max: b } = self.cell_area(n);
            SchShape {
                kind: ShapeKind::Rect { a, b, radius: 0 },
                width: -1,
                style: LineStyle::Solid,
                fill: self.cells[n].fill,
                colour: None,
                src: self.src,
            }
        });
        let cells: Vec<_> = (0..self.cells.len())
            .map(|n| (self.corners(n), self.cells[n].span))
            .collect();
        let lines = table_lines(self.columns.len(), &cells, self.shown);
        let lines = lines.into_iter().map(|(start, end, in_border)| {
            let line = if in_border { self.border } else { self.separators };
            SchShape {
                kind: ShapeKind::Line { start, end },
                width: line.width,
                style: line.style,
                fill: SchFill::None,
                colour: line.colour,
                src: self.src,
            }
        });
        fills.chain(lines).collect()
    }

    /// The text in a cell, as a text box that fills it. `None` for a cell that shows none.
    pub fn text(&self, cell: usize) -> Option<SchText> {
        let one = self
            .cells
            .get(cell)
            .filter(|one| !one.is_covered() && !one.text.is_empty())?;
        let area = self.cell_area(cell);
        Some(SchText {
            text: one.text.clone(),
            at: area.min,
            angle: self.angle(),
            style: one.style.clone(),
            visible: true,
            boxed: Some((area.max.x - area.min.x, area.max.y - area.min.y)),
            src: self.src,
        })
    }
}

/// The corners of a cell from the top left and clockwise, and how many columns and rows it covers.
pub type CellBox = ([Point; 4], (u32, u32));

/// The lines that a table on a sheet or a board draws, each with whether it is drawn as the border is. `cells` are all
/// there are, row by row.
pub fn table_lines(columns: usize, cells: &[CellBox], shown: TableLines) -> Vec<(Point, Point, bool)> {
    if columns == 0 || cells.is_empty() || !cells.len().is_multiple_of(columns) {
        return Vec::new();
    }
    let rows = cells.len() / columns;
    let mut lines = Vec::new();
    for (n, (corners, span)) in cells.iter().enumerate() {
        let (row, column) = (n / columns, n % columns);
        let in_header = row == 0 && shown.header;
        let ends_inside = |from: usize, span: u32, all: usize| span != 0 && from + span as usize != all;
        if column + 1 < columns && (in_header || shown.columns) && ends_inside(column, span.0, columns) {
            lines.push((corners[1], corners[2], in_header));
        }
        if row + 1 < rows && (in_header || shown.rows) && ends_inside(row, span.1, rows) {
            lines.push((corners[2], corners[3], in_header));
        }
    }
    if shown.outside {
        let corner = |row: usize, column: usize, n: usize| cells[row * columns + column].0[n];
        let corners = [
            corner(0, 0, 0),
            corner(0, columns - 1, 1),
            corner(rows - 1, columns - 1, 2),
            corner(rows - 1, 0, 3),
        ];
        lines.extend((0..4).map(|n| (corners[n], corners[(n + 1) % 4], true)));
    }
    lines
}
