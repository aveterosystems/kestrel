//! Tables drawn on a sheet, and their cells.
//!
//! The words and their order are ported from KiCad's `eeschema/sch_io/kicad_sexpr/sch_io_kicad_sexpr.cpp`.
//! Copyright (C) 2020 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::*;

use super::super::fragment::Fragment;
use super::super::uuid::Uuids;
use super::UNSAVED;
use super::drawings::change_corners;
use super::looks::{fill, put, stroke};
use super::words::Words;
use crate::{Error, Node, Tree, length, number, quote};

/// The first of the names for cells that are new in a table. The ones before go to the table and to copied cells.
const FIRST_NAME: u32 = 1 << 20;

fn yes(on: bool) -> &'static str {
    if on { "yes" } else { "no" }
}

/// Two switches and how the lines are drawn that they put on. KiCad leaves that out when both are off.
fn lines(name: &str, switches: [(&str, bool); 2], line: TableLine) -> String {
    let [(first, one), (second, other)] = switches;
    let looks = match one || other {
        true => format!(" {}", stroke(line.width, line.style, line.colour, "solid")),
        false => String::new(),
    };
    format!("({name} ({first} {}) ({second} {}){looks})", yes(one), yes(other))
}

/// What a table says about itself, apart from its name and cells.
fn lists(table: &Table) -> [(&'static str, String); 5] {
    let TableLines {
        outside,
        header,
        rows,
        columns,
    } = table.shown;
    let sizes = |name: &str, sizes: &[Nm]| {
        let sizes: String = sizes.iter().map(|&size| format!(" {}", length(size))).collect();
        format!("({name}{sizes})")
    };
    let border = lines("border", [("external", outside), ("header", header)], table.border);
    let separators = lines("separators", [("rows", rows), ("cols", columns)], table.separators);
    [
        ("column_count", format!("(column_count {})", table.columns.len())),
        ("border", border),
        ("separators", separators),
        ("column_widths", sizes("column_widths", &table.columns)),
        ("row_heights", sizes("row_heights", &table.rows)),
    ]
}

/// Where a cell begins, and the corner across from there.
fn ends(table: &Table, cell: usize) -> (Point, Point) {
    let (row, column) = table.place_of(cell);
    let (across, down) = table.cells[cell].span;
    let far = table.corner(row + down.max(1) as usize, column + across.max(1) as usize);
    (table.corner(row, column), far)
}

fn span((across, down): (u32, u32)) -> String {
    format!("(span {across} {down})")
}

impl Words {
    fn cell(self, table: &Table, n: usize, uuid: &str) -> String {
        let cell = &table.cells[n];
        let (from, to) = ends(table, n);
        let size = to - from;
        let (words, sim) = (quote(&cell.text), self.flag("exclude_from_sim", false));
        let place = format!("(at {} {} {})", length(from.x), length(from.y), number(table.angle()));
        let size = format!("(size {} {})", length(size.x), length(size.y));
        let (margins, span) = (super::looks::usual_margins(cell.style.size.1), span(cell.span));
        let (fill, effects) = (fill(cell.fill), self.effects(&cell.style, false));
        let uuid = self.uuid(uuid);
        format!("(table_cell {words}{sim} {place} {size} {margins} {span} {fill} {effects} {uuid})")
    }

    /// `name` gives a new uuid each time.
    pub fn table(self, table: &Table, name: &mut dyn FnMut() -> String) -> String {
        let about: Vec<_> = lists(table).into_iter().map(|(_, text)| text).collect();
        let (about, uuid) = (about.join(" "), self.uuid(&name()));
        let cells = (0..table.cells.len()).map(|n| format!(" {}", self.cell(table, n, &name())));
        format!("(table {about} {uuid} (cells{}))", cells.collect::<String>())
    }

    /// `src` is the number of the table, for the names of its new cells.
    pub fn change_table(
        self,
        f: &mut Fragment,
        (tree, node): (&Tree, Node),
        (old, new): (&Table, &Table),
        (uuids, src): (&Uuids, u32),
    ) -> Result<(), Error> {
        for ((name, was), (_, is)) in lists(old).into_iter().zip(lists(new)) {
            if was != is {
                let before = ["column_count", "border", "separators", "column_widths"];
                put(f, node, name, &before, Some(&is))?;
            }
        }
        let list = node.get("cells").ok_or(UNSAVED)?;
        let own = |table: &Table| table.cells.iter().map(|cell| cell.src).collect::<Vec<_>>();
        if own(old) == own(new) {
            for (n, cell) in list.args().enumerate() {
                self.change_cell(f, cell, (old, n), (new, n))?;
            }
            return Ok(());
        }
        let mut cells = String::from("(cells");
        for (n, cell) in new.cells.iter().enumerate() {
            let from = old
                .cells
                .iter()
                .position(|was| was.src == cell.src && cell.src.is_some());
            let text = match from.zip(cell.src.and_then(|src| tree.node(src))) {
                Some((from, node)) => {
                    let mut own = Fragment::of(tree, node)?;
                    self.change_cell(&mut own, node, (old, from), (new, n))?;
                    own.finish()?
                }
                None => self.cell(new, n, &uuids.make(src, FIRST_NAME + n as u32)),
            };
            cells += &format!(" {text}");
        }
        f.swap(list, cells + ")")
    }

    /// Changes a cell from what it was in one table to what it is in another.
    fn change_cell(
        self,
        f: &mut Fragment,
        node: Node,
        (old_table, from): (&Table, usize),
        (table, n): (&Table, usize),
    ) -> Result<(), Error> {
        let (old, new) = (&old_table.cells[from], &table.cells[n]);
        change_corners(f, node, ends(table, n))?;
        if old_table.upright != table.upright {
            f.angle(
                node.get("at").or_else(|| node.get("start")).ok_or(UNSAVED)?,
                table.angle(),
            )?;
        }
        if old.text != new.text {
            let mut words = crate::schematic::words_of(node);
            f.replace(words.next().ok_or(UNSAVED)?, &quote(&new.text))?;
        }
        if old.span != new.span {
            put(
                f,
                node,
                "span",
                &["at", "size", "end", "margins"],
                Some(&span(new.span)),
            )?;
        }
        if old.fill != new.fill {
            let before = ["at", "size", "end", "margins", "span", "stroke"];
            put(f, node, "fill", &before, Some(&fill(new.fill)))?;
        }
        self.restyle(f, node, &old.style, &new.style)
    }
}
